// Non-activating preview for the main tray icon and the two device icons.
// NIN_POPUPOPEN is the shell signal. A short dwell also covers Explorer
// builds which send only WM_MOUSEMOVE in the overflow flyout.
enum { TIP_TIMER=7, TIP_W=282, TIP_H=76, SUMMARY_W=232 };
static int target=-1, hintShown;
static POINT anchor;
static ULONGLONG dwell;
static wchar_t hintText[2][112];

static void dismiss_hint(void) {
    if (target<0) return;
    KillTimer(window,TIP_TIMER);
    if (hintShown) ShowWindow(hint,SW_HIDE);
    target=-1;
    hintShown=0;
}

static void hint_content(void) {
    if (target<0 || !hint) return;
    if (target==0) {
        for (int i=0;i<2;i++) {
            wchar_t pct[32];
            display(i,pct);
            wsprintfW(hintText[i],L"%s    %s%s%s",names[i],
                values[i].state==OK?pct:stateName[values[i].state],
                values[i].charging?L"  ·  Зарядка":L"",demo?L"  ·  Демо":L"");
        }
    } else {
        int i=target-1;
        Reading r=values[i];
        wchar_t pct[32];
        display(i,pct);
        wsprintfW(hintText[0],L"%s    %s%s",names[i],pct,demo?L"  ·  Демо":L"");
        if (r.state!=OK) lstrcpyW(hintText[1],stateName[r.state]);
        else if (!i) wsprintfW(hintText[1],L"%d мВ  ·  Оценка по напряжению  %s",
                r.mv,r.pid==ACB?lastManual:stamp);
        else wsprintfW(hintText[1],L"%s  ·  %s  %s",r.pid==CABLE?L"USB":L"2,4 ГГц",
                r.charging?L"Идёт зарядка":L"Нет признака зарядки",stamp);
    }
    SetWindowTextW(hint,hintText[0]);
    InvalidateRect(hint,NULL,FALSE);
}

static int hint_width(void) { return target==0 && !demo ? SUMMARY_W : TIP_W; }

static void hint_row(int i,int y,int width) {
    Reading r=values[i];
    wchar_t amount[32];
    display(i,amount);
    COLORREF ink=r.state!=OK?muted:(r.charging?green:(r.level<=20?red:light));
    label(17,y,width-102,15,400,RGB(214,218,226),0,names[i]);
    label(width-84,y,67,15,400,ink,DT_RIGHT,amount);
}
static void draw_hint(void) {
    int width=hint_width();
    box(0,0,width+3,TIP_H+3,1,bg);
    if (target==0) {
        hint_row(0,11,width);
        hint_row(1,42,width);
    } else if (target>0) {
        hint_row(target-1,12,width);
        label(17,41,width-32,13,400,muted,0,hintText[1]);
    }
    if (demo) label(144,13,44,11,400,muted,DT_CENTER,L"Демо");
}
static LRESULT CALLBACK hint_proc(HWND w,UINT m,WPARAM a,LPARAM b) {
    if (m==WM_NCHITTEST) return HTTRANSPARENT;
    if (m==WM_ERASEBKGND) return 1;
    if (m==WM_PAINT || m==WM_PRINTCLIENT) {
        PAINTSTRUCT ps;
        HDC dc=m==WM_PRINTCLIENT?(HDC)a:BeginPaint(w,&ps);
        HDC prev=canvas;
        int saved=scale;
        scale=(int)(GetDpiForWindow(w)*100/96);
        RECT bounds;
        GetClientRect(w,&bounds);
        int width=bounds.right,height=bounds.bottom;
        // Downsample a 3x off-screen pass. The tray stays smooth even
        // with desktop font smoothing disabled or fractional scaling.
        HDC buffer=CreateCompatibleDC(dc);
        HBITMAP surface=CreateCompatibleBitmap(dc,3*width,3*height);
        int buffered=buffer && surface;
        canvas=buffered?buffer:dc;
        HGDIOBJ oldBitmap=buffered?SelectObject(canvas,surface):NULL;
        HGDIOBJ oldPen=SelectObject(canvas,GetStockObject(NULL_PEN));
        SetBkMode(canvas,TRANSPARENT);
        if (buffered) scale*=3;
        draw_hint();
        SelectObject(canvas,oldPen);
        if (buffered) {
            SetStretchBltMode(dc,HALFTONE);
            SetBrushOrgEx(dc,0,0,NULL);
            StretchBlt(dc,0,0,width,height,buffer,0,0,3*width,3*height,SRCCOPY);
            SelectObject(buffer,oldBitmap);
        }
        if (surface) DeleteObject(surface);
        if (buffer) DeleteDC(buffer);
        canvas=prev; scale=saved;
        if (m==WM_PAINT) EndPaint(w,&ps);
        return 0;
    }
    return DefWindowProcW(w,m,a,b);
}

static void hint_tick(void) {
    if (target<0 || !hint) return;
    POINT p;
    int limit=(int)(GetDpiForWindow(hint)*10/96);
    if (!GetCursorPos(&p) || p.x<anchor.x-limit || p.x>anchor.x+limit ||
        p.y<anchor.y-limit || p.y>anchor.y+limit || (GetAsyncKeyState(VK_LBUTTON)&0x8000)) {
        dismiss_hint();
        return;
    }
    if (hintShown || GetTickCount64()<dwell) return;
    MONITORINFO mi={0};
    mi.cbSize=sizeof mi;
    if (!GetMonitorInfoW(MonitorFromPoint(p,MONITOR_DEFAULTTONEAREST),&mi)) {
        dismiss_hint();
        return;
    }
    // Probe this monitor while still hidden, so the width follows its DPI.
    SetWindowPos(hint,NULL,p.x,p.y,1,1,SWP_NOACTIVATE|SWP_NOZORDER);
    int dpi=(int)GetDpiForWindow(hint);
    int width=(hint_width()*dpi+95)/96, height=(TIP_H*dpi+95)/96;
    int x=p.x-width/2,y=p.y-height-dpi/4;
    if (x+width>mi.rcWork.right-5) x=mi.rcWork.right-5-width;
    if (x<mi.rcWork.left+5) x=mi.rcWork.left+5;
    if (y+height>mi.rcWork.bottom-5) y=mi.rcWork.bottom-height-5;
    if (y<mi.rcWork.top+5) y=p.y+dpi/4;
    hint_content();
    hintShown=1;
    SetWindowPos(hint,HWND_TOPMOST,x,y,width,height,SWP_NOACTIVATE|SWP_SHOWWINDOW);
}

static void tray_hover(int id,UINT event) {
    if (!hint || closing) return;
    if (event==NIN_POPUPCLOSE) {
        if (target==id) dismiss_hint();
        return;
    }
    if (GetAsyncKeyState(VK_LBUTTON)&0x8000) { dismiss_hint(); return; }
    if (target!=id) {
        dismiss_hint();
        target=id;
        dwell=GetTickCount64()+230;
        if (!SetTimer(window,TIP_TIMER,80,NULL)) { target=-1; return; }
    }
    if (!GetCursorPos(&anchor)) { dismiss_hint(); return; }
    if (event==NIN_POPUPOPEN) { dwell=0; hint_tick(); }
}
