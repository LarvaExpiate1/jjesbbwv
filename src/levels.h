// The shell owns visibility and ordering. Modify in place to retain user placement.
#include "glyph.h"
enum { STRIP=4 };
static int tileStyle=STRIP, present[2], stripOffset, stripReady;
static void sync_strip(int redraw);
static NOTIFYICONDATAW tiles[2];

static int taskbar_is_light(void) {
    DWORD pale=0,size=sizeof pale;
    RegGetValueW(HKEY_CURRENT_USER,L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                 L"SystemUsesLightTheme",RRF_RT_REG_DWORD,NULL,&pale,&size);
    return pale!=0;
}

static HICON device_icon(int index,int pct,int powered,int pale) {
    int n=GetSystemMetrics(SM_CXSMICON);
    if (n<16 || n>MAX_ICON) n=32;
    BITMAPINFO bi={0};
    bi.bmiHeader.biSize=sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth=n;
    bi.bmiHeader.biHeight=-n; // top-down DIB
    bi.bmiHeader.biPlanes=1;
    bi.bmiHeader.biBitCount=32;
    void *data=NULL;
    HBITMAP color=CreateDIBSection(NULL,&bi,DIB_RGB_COLORS,&data,NULL,0);
    if (!color || !data) {
        if (color) DeleteObject(color);
        return NULL;
    }
    uint32_t *pixels=data;
    render_tile(pixels,n,index,tileStyle==STRIP?COMBINED:tileStyle,pct,powered,pale);
    BYTE mask[MAX_ICON*MAX_ICON/8]={0};
    int stride=2*((n+15)/16);
    for(int y=0;y<n;y++) for(int x=0;x<n;x++)
        if (!(pixels[y*n+x]>>24)) mask[y*stride+x/8]|=(BYTE)(128u>>(x%8));
    ICONINFO ii={0};
    ii.fIcon=TRUE;
    ii.hbmColor=color;
    ii.hbmMask=CreateBitmap(n,n,1,1,mask);
    HICON icon=NULL;
    if (ii.hbmMask) {
        icon=CreateIconIndirect(&ii);
        DeleteObject(ii.hbmMask);
    }
    DeleteObject(color);
    return icon;
}

// Windows binds each GUID to its executable path. A second portable copy
// in a different folder needs a separate namespace.
static GUID device_id(int index) {
    GUID id={0x87721aa2,0xf9be,0x4b81,{0xad,0x5c,0xeb,0x8b,0x2a,0xb6,0xd3,0x61}};
    for (int k=0;exePath[k];k++) {
        unsigned c=exePath[k];
        if (c>='A' && c<='Z') c+='a'-'A';
        id.Data1=(id.Data1^c)*16777619u;
    }
    id.Data4[7]+=(BYTE)index;
    return id;
}

static void update_devices(int restart,int removeAll) {
    int pale=taskbar_is_light();
    for(int i=0;i<2;i++) {
        NOTIFYICONDATAW *t=&tiles[i];
        if (restart) present[i]=0;
        if (removeAll || tileStyle==HIDDEN || (tileStyle==STRIP && stripReady)) {
            if (present[i]) Shell_NotifyIconW(NIM_DELETE,t);
            present[i]=0;
            continue;
        }
        t->cbSize=sizeof *t; t->uID=2+i; t->hWnd=window;
        t->guidItem=device_id(i);
        t->uFlags=NIF_MESSAGE|NIF_TIP|NIF_ICON|NIF_GUID|(hint?0:NIF_SHOWTIP);
        t->uCallbackMessage=TRAY+10+i;
        Reading r=values[i];
        t->hIcon=device_icon(i,r.state==OK?r.level:-1,r.charging,pale);
        if (!t->hIcon) continue;
        wchar_t amount[32];
        display(i,amount);
        wsprintfW(t->szTip,L"%s   %s%s%s",names[i],r.state==OK?amount:stateName[r.state],
            r.charging?L" · Зарядка":(r.state==OK && r.pid==ACB?L" (вручную)":L""),demo?L" · Демо":L"");
        present[i]=register_icon(t,!present[i]);
        DestroyIcon(t->hIcon);
        t->hIcon=NULL;
    }
}
