// A small independent layered window, anchored to the notification area.
// Never reparent Explorer windows or modify the user's taskbar settings.
enum { STRIP_W=144, STRIP_H=30, STRIP_TIMER=8 };
static HWND strip;
static int stripWidth, dragStart, dragOffset, dragging, moved;
static RECT previous;


static HBITMAP surface32(int width,int height,uint32_t **data) {
    BITMAPINFO bi={0};
    bi.bmiHeader.biSize=sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth=width;
    bi.bmiHeader.biHeight=-height;
    bi.bmiHeader.biPlanes=1;
    bi.bmiHeader.biBitCount=32;
    void *memory=NULL;
    HBITMAP dib=CreateDIBSection(NULL,&bi,DIB_RGB_COLORS,&memory,NULL,0);
    *data=memory;
    return dib;
}

static uint32_t strip_color(int i,int pale) {
    Reading r=values[i];
    if (r.state!=OK) return pale?0x646770:0xaaafb7;
    if (r.charging) return pale?0x03764e:0x5be5b0;
    if (r.level<=20) return pale?0xc61530:0xff5962;
    return pale?0x15171c:0xf6f7fa;
}

static int strip_render(HDC dc,int width,int height,int pale,uint32_t *output) {
    uint32_t *mask=NULL;
    HBITMAP hi=surface32(width*3,height*3,&mask);
    HDC buf=CreateCompatibleDC(dc);
    if (!buf || !hi || !mask) {
        if (buf) DeleteDC(buf);
        if (hi) DeleteObject(hi);
        return 0;
    }
    HDC saved=canvas;
    int savedScale=scale;
    HGDIOBJ old=SelectObject(buf,hi);
    canvas=buf;
    SetBkMode(buf,TRANSPARENT);
    SelectObject(buf,GetStockObject(NULL_PEN));
    for(int j=0;j<width*height*9;j++) mask[j]=0;
    uint32_t colors[2];
    for(int i=0;i<2;i++) {
        colors[i]=strip_color(i,pale);
        int x=i*STRIP_W/2;
        scale=(width*150+STRIP_W/2)/STRIP_W;
        symbol(i,2*x+6,12);
        scale=(width*300+STRIP_W/2)/STRIP_W;
        wchar_t level[20];
        if (values[i].state!=OK) lstrcpyW(level,L"—");
        else wsprintfW(level,L"%d%%",values[i].level);
        label(x+25,4,46,14,400,RGB(255,255,255),0,level);
    }
    GdiFlush();
    scale=savedScale; canvas=saved;
    for(int y=0;y<height;y++) for(int x=0;x<width;x++) {
        unsigned total=0;
        for(int a=0;a<3;a++) for(int b=0;b<3;b++) {
            uint32_t dot=mask[(3*y+a)*width*3+3*x+b];
            unsigned intensity=(dot>>16)&255;
            total+=intensity;
        }
        unsigned alpha=(total+4)/9;
        // Keep the gaps between the glyphs draggable.
        if (!alpha) alpha=1;
        uint32_t c=colors[x>=width/2];
        output[y*width+x]=(alpha<<24)|((((c>>16)&255)*alpha+127)/255<<16)|
            ((((c>>8)&255)*alpha+127)/255<<8)|(((c&255)*alpha+127)/255);
    }
    SelectObject(buf,old);
    DeleteDC(buf); DeleteObject(hi);
    return 1;
}

static int paint_strip(RECT area) {
    int w=area.right-area.left,h=area.bottom-area.top;
    uint32_t *pixels=NULL;
    HBITMAP bitmap=surface32(w,h,&pixels);
    HDC dc=CreateCompatibleDC(NULL);
    int ok=0;
    if (dc && bitmap && pixels) {
        HGDIOBJ old=SelectObject(dc,bitmap);
        if (strip_render(dc,w,h,taskbar_is_light(),pixels)) {
            POINT dest={area.left,area.top},src={0,0};
            SIZE size={w,h};
            BLENDFUNCTION blend={AC_SRC_OVER,0,255,AC_SRC_ALPHA};
            ok=UpdateLayeredWindow(strip,NULL,&dest,&size,dc,&src,0,&blend,ULW_ALPHA);
        }
        SelectObject(dc,old);
    }
    if (bitmap) DeleteObject(bitmap);
    if (dc) DeleteDC(dc);
    return ok;
}

static int strip_layout(int redraw) {
    HWND bar=FindWindowW(L"Shell_TrayWnd",NULL);
    HWND trayArea=bar?FindWindowExW(bar,NULL,L"TrayNotifyWnd",NULL):NULL;
    RECT br,tr,fr;
    if (!strip || !bar || !trayArea || !GetWindowRect(bar,&br) || !GetWindowRect(trayArea,&tr)) return 0;
    int dpi=(int)GetDpiForWindow(bar);
    if (dpi<72 || dpi>576) return 0;
    int w=(STRIP_W*dpi+48)/96,h=(STRIP_H*dpi+48)/96;
    if (br.right-br.left<br.bottom-br.top || br.bottom-br.top<h ||
        tr.left<=br.left+w+20 || tr.left>=br.right || tr.right<=tr.left) return 0;
    POINT corner={br.left+1,br.top+1};
    MONITORINFO mi={0};
    mi.cbSize=sizeof mi;
    if (!GetMonitorInfoW(MonitorFromPoint(corner,MONITOR_DEFAULTTONEAREST),&mi)) return 0;
    RECT screen=mi.rcMonitor;
    HWND fg=GetForegroundWindow();
    int full=fg && fg!=bar && fg!=window && fg!=strip && fg!=GetShellWindow() &&
        GetWindowRect(fg,&fr) && fr.left<=screen.left && fr.top<=screen.top &&
        fr.right>=screen.right && fr.bottom>=screen.bottom;
    if (full || !IsWindowVisible(bar) || br.top>screen.bottom-h || br.bottom<screen.top+h) {
        if (IsWindowVisible(strip)) ShowWindow(strip,SW_HIDE);
        return 1;
    }
    int edge=tr.left-(6*dpi+48)/96;
    int left=edge-w-(stripOffset*dpi+48)/96;
    if (left<br.left+6) left=br.left+6;
    int y=br.top+(br.bottom-br.top-h)/2;
    RECT area={left,y,left+w,y+h};
    if (redraw || !IsWindowVisible(strip) || left!=previous.left || y!=previous.top ||
        previous.right!=area.right || previous.bottom!=area.bottom) {
        if (!paint_strip(area)) return 0;
        previous=area;
        stripWidth=w;
        SetWindowPos(strip,HWND_TOPMOST,left,y,w,h,SWP_NOACTIVATE|SWP_SHOWWINDOW);
    }
    return 1;
}

static void sync_strip(int redraw) {
    int was=stripReady;
    stripReady=tileStyle==STRIP && !closing && strip_layout(redraw);
    if (!stripReady && strip && IsWindowVisible(strip)) ShowWindow(strip,SW_HIDE);
    if (was!=stripReady) update_devices(0,0);
}

static LRESULT CALLBACK strip_proc(HWND w,UINT m,WPARAM a,LPARAM b) {
    POINT p;
    switch (m) {
    case WM_MOUSEACTIVATE: return MA_NOACTIVATE;
    case WM_LBUTTONDOWN:
        dismiss_hint();
        if (GetCursorPos(&p)) {
            dragStart=p.x; dragOffset=stripOffset; dragging=1; moved=0;
            SetCapture(w);
        }
        return 0;
    case WM_MOUSEMOVE:
        if (dragging && GetCursorPos(&p)) {
            int delta=dragStart-p.x;
            if (delta>4 || delta< -4 || moved) {
                moved=1;
                int dpi=(int)GetDpiForWindow(w);
                stripOffset=dragOffset+delta*96/(dpi?dpi:96);
                if (stripOffset<0) stripOffset=0;
                if (stripOffset>16384) stripOffset=16384;
                sync_strip(0);
            }
        } else {
            TRACKMOUSEEVENT e={sizeof e,TME_LEAVE,w,0};
            TrackMouseEvent(&e);
            tray_hover((short)b<stripWidth/2?1:2,WM_MOUSEMOVE);
        }
        return 0;
    case WM_MOUSELEAVE: dismiss_hint(); return 0;
    case WM_CAPTURECHANGED: dragging=0; return 0;
    case WM_LBUTTONUP:
        if (!dragging) return 0;
        dragging=0; ReleaseCapture();
        if (moved) { if (!demo) preferences(1); }
        else { settings=0; show_panel(); }
        return 0;
    case WM_RBUTTONUP:
        dismiss_hint(); settings=1; show_panel(); return 0;
    }
    return DefWindowProcW(w,m,a,b);
}
