// Compact high-contrast battery values for Explorer's small icon slots.
// A top stripe identifies the headset, a bottom stripe the mouse.
static int numbers=1, present[2];
static NOTIFYICONDATAW tiles[2];
static HICON number_icon(int index, int pct, int powered) {
    static const BYTE digits[10][5]={
        {7,5,5,5,7},{2,6,2,2,7},{7,1,7,4,7},{7,1,7,1,7},{5,5,7,1,1},
        {7,4,7,1,7},{7,4,7,5,7},{7,1,1,1,1},{7,5,7,5,7},{7,5,7,1,7}
    };
    static DWORD pixels[32*32];
    static BYTE mask[128];
    DWORD accent=powered?0xff5cdda6u:0xffff3a42u;
    DWORD ink=(!powered && pct<=20)?accent:0xfffafafau;
    int count=pct==100?3:(pct>=10?2:1);
    int cell=count==3?2:4, left=(32-cell*(count*4-1))/2;
    for (int i=0;i<128;i++) mask[i]=0;
    for (int y=0;y<32;y++) for (int x=0;x<32;x++) {
        int edge=x<3 || x>=29 || y<3 || y>=29;
        int stripe=index?y>=29:y<3;
        pixels[y*32+x]=edge && stripe?accent:0xff17191eu;
    }
    for(int j=count-1;j>=0;j--,pct/=10) {
        int start=left+j*cell*4;
        for(int y=0;y<20;y++) for(int x=0;x<3*cell;x++)
            if (digits[pct%10][y/4] & (4>>(x/cell))) pixels[32*(y+6)+start+x]=ink;
    }
    return CreateIcon(GetModuleHandleW(NULL),32,32,1,32,mask,(BYTE*)pixels);
}
static void update_numbers(int restart,int removeAll) {
    for(int i=0;i<2;i++) {
        NOTIFYICONDATAW *t=&tiles[i];
        if (restart) present[i]=0;
        if (removeAll || !numbers || values[i].state!=OK) {
            if (present[i]) Shell_NotifyIconW(NIM_DELETE,t);
            present[i]=0;
            continue;
        }
        t->cbSize=sizeof *t; t->uID=2+i; t->hWnd=window;
        t->uFlags=NIF_MESSAGE|NIF_TIP|NIF_ICON; t->uCallbackMessage=TRAY;
        t->hIcon=number_icon(i,values[i].level,values[i].charging);
        if (!t->hIcon) continue;
        wchar_t amount[32];
        display(i,amount);
        wsprintfW(t->szTip,L"%s   %s%s%s",names[i],amount,values[i].pid==ACB?L" (вручную)":L"",demo?L" · Демо":L"");
        if (!present[i] || !Shell_NotifyIconW(NIM_MODIFY,t)) present[i]=Shell_NotifyIconW(NIM_ADD,t);
        DestroyIcon(t->hIcon);
        t->hIcon=NULL;
    }
}
