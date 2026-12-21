// Included once by pulse.c. All device I/O runs on one worker thread.
#ifndef PULSE_FAKE_IO
static int transfer(HANDLE h, int send, uint8_t *data, int len, DWORD timeout) {
    OVERLAPPED op={0};
    DWORD done=0;
    op.hEvent=CreateEventW(NULL,TRUE,FALSE,NULL);
    if (!op.hEvent) return 0;
    BOOL ok=send ? WriteFile(h,data,len,&done,&op) : ReadFile(h,data,len,&done,&op);
    if (!ok && GetLastError()==ERROR_IO_PENDING) {
        if (WaitForSingleObject(op.hEvent,timeout)!=WAIT_OBJECT_0) {
            CancelIoEx(h,&op);
            GetOverlappedResult(h,&op,&done,TRUE); // keep op and buffer alive through cancellation
        } else ok=GetOverlappedResult(h,&op,&done,FALSE);
    }
    CloseHandle(op.hEvent);
    return ok ? (int)done : 0;
}

#endif

static int compx(HANDLE h, int cmd, uint8_t *answer) {
    uint8_t q[17];
    if (!mouse_request(q,cmd) || transfer(h,1,q,17,400)!=17) return 0;
    for (int attempt=0;attempt<4;attempt++) {
        int n=transfer(h,0,answer,17,180);
        if (mouse_reply(answer,n,cmd)) return 1;
    }
    return 0;
}

static void read_mouse(HANDLE h, Reading *r) {
    uint8_t p[17];
    if (r->pid==RADIO && compx(h,3,p) && !p[6]) return;
    if (!compx(h,4,p)) return;
    r->level=p[6]; r->charging=p[7]; r->state=OK;
}

static int adf_exchange(HANDLE h, uint8_t code, const uint8_t *body, int size, int wait, int *mv) {
    uint8_t packet[65];
    if (!pack_adf(packet,code,body,size) || transfer(h,1,packet,65,450)!=65) return 0;
    ULONGLONG end=GetTickCount64()+wait;
    for (;;) {
        ULONGLONG now=GetTickCount64();
        if (now>=end) break;
        int n=transfer(h,0,packet,65,(DWORD)(end-now));
        if (!n) break;
        if (mv && (*mv=voltage_reply(packet,n))!=0) break;
    }
    return 1;
}

static int read_adf(HANDLE h) {
    static const uint8_t setup[]={80,65,6,1,13,0,0x25,0x34,0x12,90,90,1,0,0,0,240,0,0,0};
    static const uint8_t mode[]={80,65,14,2,1,0xe0};
    static const uint8_t remote[]={80,65,14,3,2,0xe1,1};
    static const uint8_t check[]={80,65,14,4,1,0xe0};
    static const uint8_t battery[]={80,65,6,5,1,0,0x31};
    uint8_t on=1,off=2;
    int mv=0;
    if (!adf_exchange(h,0x84,&on,1,50,NULL)) return 0;
    if (adf_exchange(h,0x85,&on,1,60,NULL) &&
        adf_exchange(h,0x80,setup,sizeof setup,450,NULL) &&
        adf_exchange(h,0x80,mode,sizeof mode,120,NULL) &&
        adf_exchange(h,0x80,remote,sizeof remote,120,NULL) &&
        adf_exchange(h,0x80,check,sizeof check,120,NULL))
        adf_exchange(h,0x80,battery,sizeof battery,450,&mv);
    return adf_exchange(h,0x85,&off,1,60,NULL) ? mv : -1;
}

// Older LIGHTSPEED bridge. Never enter this session on a timer.
// No firmware payloads. Always request exit, including on a missing entry ACK.
static int acb_send(HANDLE h,int input,int op,const uint8_t *payload,int n) {
    uint8_t buf[515]={6,0,3};
    buf[1]=(uint8_t)op;
    if (n) {
        buf[3]=(uint8_t)n;
        for (int i=0;i<n;i++) buf[5+i]=payload[i];
    }
    if (transfer(h,1,buf,515,800)!=515) return 0;
    for (int k=0;k<8;k++) {
        if (transfer(h,0,buf,input,110)>=2 && buf[0]==6) return 1;
    }
    return 0;
}

static int acb_query(HANDLE h,int input,const uint8_t *cmd,int n,int status) {
    if (!acb_send(h,input,4,cmd,n)) return -1;
    for (int k=0;k<36;k++) {
        uint8_t p[64]={6};
        if (!HidD_GetFeature(h,p,64)) return -1;
        if (p[1]==80 && p[2]==73) {
            if (status) {
                for (int i=3;i<=60;i++)
                    if (p[i]==2 && !p[i+1] && p[i+2]==0xe3) return p[i+3];
            } else {
                int mv=voltage_reply(p,64);
                if (mv) return mv;
                for (int i=3;i<=57;i++)
                    if (p[i]==7 && !p[i+1] && p[i+2]==6 && (p[i+3]&128) && !p[i+4]) return 0;
            }
        }
        Sleep(30);
    }
    return -1;
}

static int read_acb(HANDLE h,int input) {
    const uint8_t status[]={80,65,14,1,1,0xe3};
    const uint8_t route[]={80,65,14,3,2,0xe1,1};
    uint8_t power[]={80,65,6,2,1,0,0x31};
    int mv=0;
    if (acb_send(h,input,1,NULL,0)) {
        for (int k=0;k<12;k++) {
            uint8_t p[64]={6};
            if (!HidD_GetFeature(h,p,64) || p[1]==255) break;
        }
        if (acb_query(h,input,status,sizeof status,1)==1) {
            mv=acb_query(h,input,power,sizeof power,0);
            if (!mv && acb_send(h,input,4,route,sizeof route)) {
                power[3]=4;
                mv=acb_query(h,input,power,sizeof power,0);
            }
        }
    }
    if (!acb_send(h,input,8,NULL,0)) return -1;
    return mv>0 ? mv : 0;
}

#ifndef PULSE_FAKE_IO
static HANDLE open_path(const wchar_t *path,DWORD rights) {
    return CreateFileW(path,rights,FILE_SHARE_READ|FILE_SHARE_WRITE,NULL,OPEN_EXISTING,
                       rights ? FILE_FLAG_OVERLAPPED : 0,NULL);
}
static int identify(HANDLE file,HIDD_ATTRIBUTES *a,HIDP_CAPS *caps) {
    PHIDP_PREPARSED_DATA pd=NULL;
    a->Size=sizeof *a;
    if (!HidD_GetAttributes(file,a) || !supported(a->VendorID,a->ProductID)) return 0;
    if (!HidD_GetPreparsedData(file,&pd)) return 0;
    int ok=HidP_GetCaps(pd,caps)==HIDP_STATUS_SUCCESS;
    HidD_FreePreparsedData(pd);
    return ok;
}
static int matches(int pid,const HIDP_CAPS *c) {
    return layout(pid,c->UsagePage,c->Usage,c->InputReportByteLength,
                  c->OutputReportByteLength,c->FeatureReportByteLength);
}

static void probe(const wchar_t *path,Reading result[2],int manual) {
    HANDLE f=open_path(path,0);
    if (f==INVALID_HANDLE_VALUE) return;
    HIDD_ATTRIBUTES a={0};
    HIDP_CAPS caps={0};
    int found=identify(f,&a,&caps);
    CloseHandle(f);
    if (!found) return;
    int pid=a.ProductID, isMouse=a.VendorID==0x3554;
    Reading *r=&result[isMouse];
    if (r->state==OK && !(pid==CABLE && r->pid==RADIO)) return;
    if (r->state==MISSING) {
        r->state=pid==JIELI ? UNAVAILABLE : UNKNOWN_LAYOUT;
        r->pid=pid;
    }
    if (!matches(pid,&caps)) return;
    if (pid==ACB && !manual) { r->state=MANUAL; r->pid=pid; return; }
    if (r->state!=OK) { r->state=BUSY; r->pid=pid; }
    f=open_path(path,GENERIC_READ|GENERIC_WRITE);
    if (f==INVALID_HANDLE_VALUE) return;
    HIDD_ATTRIBUTES confirm={0};
    if (identify(f,&confirm,&caps) && confirm.ProductID==pid && confirm.VendorID==a.VendorID &&
        matches(pid,&caps)) {
        Reading next={SILENT,pid,0,0,0};
        if (isMouse) read_mouse(f,&next);
        else {
            int mv=pid==ADF ? read_adf(f) : read_acb(f,caps.InputReportByteLength);
            if (mv<0) next.state=RESTORE_FAILED;
            if (mv>0) { next.mv=mv; next.level=estimate(mv); next.state=OK; }
        }
        if (next.state==OK || r->state!=OK) *r=next;
    }
    CloseHandle(f);
}

static void scan_devices(Reading out[2],int manual) {
    GUID g;
    HidD_GetHidGuid(&g);
    HDEVINFO list=SetupDiGetClassDevsW(&g,NULL,NULL,DIGCF_DEVICEINTERFACE|DIGCF_PRESENT);
    if (list==INVALID_HANDLE_VALUE) return;
    for (DWORD i=0;;++i) {
        SP_DEVICE_INTERFACE_DATA info={0};
        info.cbSize=sizeof info;
        if (!SetupDiEnumDeviceInterfaces(list,NULL,&g,i,&info)) break;
        DWORD bytes=0;
        SetupDiGetDeviceInterfaceDetailW(list,&info,NULL,0,&bytes,NULL);
        if (bytes<sizeof(SP_DEVICE_INTERFACE_DETAIL_DATA_W) || bytes>65536) continue;
        PSP_DEVICE_INTERFACE_DETAIL_DATA_W d=HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,bytes);
        if (!d) break;
        d->cbSize=sizeof *d;
        if (SetupDiGetDeviceInterfaceDetailW(list,&info,d,bytes,NULL,NULL)) probe(d->DevicePath,out,manual);
        HeapFree(GetProcessHeap(),0,d);
    }
    SetupDiDestroyDeviceInfoList(list);
}

#endif
