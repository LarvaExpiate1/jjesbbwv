#define UNICODE
#define _UNICODE
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include "protocol.h"
#ifdef PULSE_CROSS
#include "winabi.h"
#else
#include <windows.h>
#include <shellapi.h>
#include <setupapi.h>
#include <hidsdi.h>
#include <hidpi.h>
#include <dwmapi.h>
#endif
#include "hid.h"

enum { W=368, H=330, TRAY=0x8001, READY=0x8002, ICON=101 };
static HWND window;
static HWND hint;
static void hint_content(void);
static void dismiss_hint(void);
static NOTIFYICONDATAW note;
static UINT restartMessage;
static int scale=100, pin, settings, busy, closing, consent, autoStart, alerts=1, demo;
static int slow=1, lastPoll, hover;
static HANDLE worker;
static Reading values[2]={{MISSING,0,0,0,0},{MISSING,0,0,0,0}}, pending[2];
static History history[2];
static wchar_t stamp[12], lastManual[12], exePath[1024], runValue[1030];
static const wchar_t *names[]={L"Logitech G435", L"Scyrox V6"};
static const wchar_t runKey[]=L"Software\\Microsoft\\Windows\\CurrentVersion\\Run";
static const wchar_t config[]=L"Software\\PulseTray";
static const wchar_t appClass[]=L"Pulse.Tray.1";
static const wchar_t *stateName[]={L"",L"Не подключено",L"Нет ответа",L"Проверить вручную",
    L"Нет данных о заряде",L"Нет доступа",L"Другой HID-интерфейс",L"Переподключи USB"};
static int px(int i) { return (i*scale+50)/100; }
static int units(int i) { return i*100/scale; }
static void repaint(void) { InvalidateRect(window,NULL,FALSE); }

static void display(int i,wchar_t *s) {
    Reading r=values[i];
    if (r.state!=OK) lstrcpyW(s,L"—");
    else wsprintfW(s,i?L"%d%%":L"≈%d%%",r.level);
}
// Keep stable GUIDs even when Explorer restarts. Use version four for hover events.
static int register_icon(NOTIFYICONDATAW *icon,int add) {
    if (!add && Shell_NotifyIconW(NIM_MODIFY,icon)) return 1;
    if (!Shell_NotifyIconW(NIM_ADD,icon)) return 0;
    icon->uVersion=NOTIFYICON_VERSION_4;
    if (!Shell_NotifyIconW(NIM_SETVERSION,icon)) icon->uVersion=0;
    return 1;
}
#include "levels.h"

static int startup(int change) {
    HKEY k;
    if (!exePath[0] || RegCreateKeyExW(HKEY_CURRENT_USER,runKey,0,NULL,0,
        KEY_QUERY_VALUE|KEY_SET_VALUE,NULL,&k,NULL)) return 0;
    static wchar_t existing[1030];
    DWORD size=sizeof existing,type=0;
    LONG rc=RegQueryValueExW(k,L"PulseTray",NULL,&type,(BYTE*)existing,&size);
    existing[1029]=0;
    int active=rc==0 && type==REG_SZ && !lstrcmpiW(existing,runValue);
    if (change) {
        if (active) rc=RegDeleteValueW(k,L"PulseTray");
        else if (rc==ERROR_FILE_NOT_FOUND) rc=RegSetValueExW(k,L"PulseTray",0,REG_SZ,
            (BYTE*)runValue,(lstrlenW(runValue)+1)*2);
        else rc=1;
        if (!rc) active=!active;
        else MessageBoxW(window,L"Не удалось изменить автозапуск. Проверь запись PulseTray.",L"Pulse",48);
    }
    RegCloseKey(k);
    return active;
}
static void preferences(int save) {
    HKEY k;
    if (RegCreateKeyExW(HKEY_CURRENT_USER,config,0,NULL,0,KEY_QUERY_VALUE|KEY_SET_VALUE,NULL,&k,NULL)) return;
    DWORD bits=(alerts?1:0)|(slow?2:0)|(tileStyle!=HIDDEN?4:0)|((DWORD)tileStyle<<3)|64u|((DWORD)stripOffset<<8), type=0, size=4;
    if (save) RegSetValueExW(k,L"Options",0,REG_DWORD,(BYTE*)&bits,4);
    else if (!RegQueryValueExW(k,L"Options",NULL,&type,(BYTE*)&bits,&size) && type==REG_DWORD && size==4) {
        alerts=bits&1; slow=(bits>>1)&1; tileStyle=(bits&4)?(int)((bits>>3)&7):HIDDEN;
        if (tileStyle>STRIP || (!(bits&64) && tileStyle==COMBINED)) tileStyle=STRIP;
        stripOffset=(int)((bits>>8)&32767);
    }
    RegCloseKey(k);
}

static void tray(int add,const wchar_t *msg) {
    wchar_t a[32],b[32];
    display(0,a); display(1,b);
    wsprintfW(note.szTip,L"Pulse%s\nG435   %s%s\nScyrox V6   %s%s",demo?L" · Демо":L"",
              a,values[0].state==OK && values[0].pid==ACB?L" (вручную)":L"",b,
              values[1].charging?L" · зарядка":L"");
    note.uFlags=NIF_MESSAGE|NIF_ICON|NIF_TIP|(hint?0:NIF_SHOWTIP);
    if (msg) {
        note.uFlags|=NIF_INFO;
        lstrcpyW(note.szInfoTitle,L"Pulse  •  Заряд");
        lstrcpynW(note.szInfo,msg,256);
        note.dwInfoFlags=NIIF_INFO;
    }
    register_icon(&note,add);
    hint_content();
    sync_strip(1);
    if (!stripReady) update_devices(add,0);
}

static DWORD WINAPI scan(void *arg) {
    for (int i=0;i<2;i++) {
        Reading blank={MISSING,0,0,0,0};
        pending[i]=blank;
    }
    scan_devices(pending,arg!=NULL);
    PostMessageW(window,READY,0,(LPARAM)(arg!=NULL));
    return 0;
}

static void refresh(int manual) {
    if (busy || closing || demo) return;
    busy=1;
    worker=CreateThread(NULL,0,scan,manual?(void*)1:NULL,0,NULL);
    if (!worker) busy=0;
    repaint();
}

static void finish(int manual) {
    WaitForSingleObject(worker,INFINITE);
    CloseHandle(worker); worker=NULL;
    busy=0;
    if (closing) { DestroyWindow(window); return; }
    SYSTEMTIME t;
    GetLocalTime(&t);
    wsprintfW(stamp,L"%02d:%02d",t.wHour,t.wMinute);
    lastPoll=(int)(GetTickCount64()/1000);
    wchar_t msg[160]={0};
    for (int i=0;i<2;i++) {
        if (pending[i].state==MANUAL && values[i].pid==ACB && values[i].state==OK) continue;
        values[i]=pending[i];
        Reading r=values[i];
        if (!i && manual && r.pid==ACB && r.state==OK) lstrcpyW(lastManual,stamp);
        if (record_level(&history[i],r,(unsigned)lastPoll) && alerts) {
            if (msg[0]) lstrcatW(msg,L"\n");
            wchar_t line[64],amount[32];
            display(i,amount);
            wsprintfW(line,L"%s   %s",names[i],amount);
            lstrcatW(msg,line);
        }
        if (r.state==RESTORE_FAILED)
            lstrcpyW(msg,L"Нет ответа после завершения опроса. Переподключи приёмник G435.");
    }
    tray(0,msg[0]?msg:NULL);
    repaint();
}

#define bg RGB(16,17,21)
#define card RGB(29,31,37)
#define muted RGB(160,166,179)
#define light RGB(245,246,250)
#define red RGB(255,58,66)
#define track RGB(57,60,70)
#define green RGB(92,221,166)
static HDC canvas;
static void box(int x,int y,int w,int h,int radius,COLORREF color) {
    HBRUSH brush=CreateSolidBrush(color);
    HGDIOBJ prev=SelectObject(canvas,brush);
    RoundRect(canvas,px(x),px(y),px(x+w)+1,px(y+h)+1,px(radius*2),px(radius*2));
    SelectObject(canvas,prev);
    DeleteObject(brush);
}
static const wchar_t *typeface=L"Segoe UI";
static void choose_typeface(void) {
    // Static named instance on Windows 11. Older systems use Segoe UI.
    const wchar_t *preferred=L"Segoe UI Variable Text";
    HFONT trial=CreateFontW(-32,0,0,0,400,0,0,0,1,0,0,4,0,preferred);
    HDC dc=CreateCompatibleDC(NULL);
    if (trial && dc) {
        wchar_t actual[64]={0};
        HGDIOBJ old=SelectObject(dc,trial);
        if (GetTextFaceW(dc,64,actual) && !lstrcmpiW(actual,preferred)) typeface=preferred;
        SelectObject(dc,old);
    }
    if (dc) DeleteDC(dc);
    if (trial) DeleteObject(trial);
}
static void label(int x,int y,int width,int size,int weight,COLORREF color,int align,const wchar_t *s) {
    HFONT font=CreateFontW(-px(size),0,0,0,weight,0,0,0,1,0,0,4,0,typeface);
    HGDIOBJ old=SelectObject(canvas,font);
    SetTextColor(canvas,color);
    RECT rect={px(x),px(y),px(x+width),px(y+size+8)};
    DrawTextW(canvas,s,-1,&rect,DT_SINGLELINE|DT_VCENTER|DT_NOPREFIX|align);
    SelectObject(canvas,old);
    DeleteObject(font);
}
#include "hints.h"

static void line(int x,int y,const signed char *pts,int n,int width,COLORREF color) {
    HPEN pen=CreatePen(0,px(width),color);
    HGDIOBJ old=SelectObject(canvas,pen);
    MoveToEx(canvas,px(x+pts[0]),px(y+pts[1]),NULL);
    for(int k=2;k<n;k+=2) LineTo(canvas,px(x+pts[k]),px(y+pts[k+1]));
    SelectObject(canvas,old);
    DeleteObject(pen);
}
#define stroke(x,y,p,w,c) line(x,y,p,sizeof(p),w,c)
static void symbol(int mouse,int x,int y) {
    static const signed char arch[]={3,23,3,16,4,12,6,8,10,5,15,3,21,3,26,5,30,8,32,12,33,16,33,23};
    static const signed char ear[]={1,23,2,20,7,17,10,18,15,30,14,33,9,35,6,34,1,23};
    static const signed char right[]={35,23,34,20,29,17,26,18,21,30,22,33,27,35,30,34,35,23};
    static const signed char shell[]={18,1,12,2,9,5,8,10,9,20,8,27,10,32,14,35,22,35,26,32,28,27,27,20,28,10,27,5,24,2,18,1};
    static const signed char split[]={9,14,18,16,27,14};
    static const signed char mid[]={18,1,18,16};
    static const signed char led[]={28,28,30,24};
    if (mouse) {
        stroke(x,y,shell,2,light); stroke(x,y,split,2,light); stroke(x,y,mid,2,light);
        box(x+16,y+5,4,7,2,red);
    } else {
        stroke(x,y,arch,2,light); stroke(x,y,ear,2,light); stroke(x,y,right,2,light);
        stroke(x,y,led,3,red);
    }
}
static void device_card(int i) {
    int y=65+i*98;
    Reading r=values[i];
    wchar_t amt[32],desc[120],extra[48];
    display(i,amt);
    box(16,y,336,88,15,(!i && hover==5)?RGB(39,41,49):card);
    symbol(i,31,y+23);
    label(82,y+9,165,16,400,light,0,names[i]);
    COLORREF c=r.charging?green:(r.level<=20?red:light);
    label(241,y+6,94,21,400,r.state==OK?c:muted,DT_RIGHT,amt);
    if (r.state!=OK) {
        if (busy && r.state==MISSING) lstrcpyW(desc,L"Поиск устройств…");
        else if (r.pid) wsprintfW(desc,L"%s  ·  %04X",stateName[r.state],r.pid);
        else lstrcpyW(desc,stateName[r.state]);
    } else if (!i && r.pid==ACB) wsprintfW(desc,L"Вручную в %s  ·  %d мВ",lastManual,r.mv);
    else {
        if (!i) wsprintfW(desc,L"LIGHTSPEED  ·  %d мВ",r.mv);
        else lstrcpyW(desc,r.pid==CABLE?L"USB":L"2,4 ГГц");
        if (r.charging) lstrcatW(desc,L"  ·  Зарядка");
        int left=remaining_minutes(&history[i]);
        if (left>=1 && left<60000 && !r.charging) {
            wsprintfW(extra,L"  ·  ≈ %d ч %02d мин",left/60,left%60);
            lstrcatW(desc,extra);
        }
    }
    label(82,y+34,254,13,400,r.state==MANUAL?red:muted,0,desc);
    box(82,y+65,254,5,3,track);
    if (r.state==OK && r.level>0) box(82,y+65,2+(252*r.level)/100,5,3,c==light?red:c);
}

static void chart(int i,int x,int y) {
    History *h=&history[i];
    label(x,y,145,12,400,muted,0,i?L"SCYROX V6":L"G435");
    box(x,y+25,145,39,8,card);
    if (h->n<2) {
        label(x,y+31,145,12,400,muted,DT_CENTER,L"Сбор данных");
        return;
    }
    HPEN pen=CreatePen(0,px(2),red);
    HGDIOBJ old=SelectObject(canvas,pen);
    for(int j=0;j<h->n;j++) {
        int u=px(x+8+j*129/(h->n-1)),v=px(y+58-h->v[j].pct*27/100);
        if (j) LineTo(canvas,u,v); else MoveToEx(canvas,u,v,NULL);
    }
    SelectObject(canvas,old); DeleteObject(pen);
}
static void draw(void) {
    static const signed char pulse[]={0,14,11,14,18,2,15,24,23,14,34,14};
    static const signed char dots[]={0,0,0,1};
    static const signed char again[]={15,5,12,2,7,1,3,3,1,7,2,12,6,15,11,15,15,12};
    static const signed char arrow[]={15,0,15,6,9,6};
    static const signed char back[]={10,0,2,8,10,16};
    static const signed char tack[]={5,0,15,0,14,8,18,12,2,12,6,8,5,0};
    static const signed char needle[]={10,12,10,19};
    box(0,0,W,H,1,bg);
    stroke(21,19,pulse,3,red);
    label(64,13,170,22,600,light,0,settings?L"Настройки":L"Pulse");
    if (settings) label(208,22,50,11,400,muted,0,L"0.3.0");
    if (hover==1 || pin) box(266,15,36,34,9,card);
    stroke(274,22,tack,2,pin?red:muted);
    stroke(274,22,needle,2,pin?red:muted);
    if (hover==2) box(312,15,36,34,9,card);
    if (settings) stroke(324,24,back,2,light);
    else for(int k=0;k<3;k++) stroke(322+k*8,31,dots,4,light);
    if (settings) {
        int enabled[3]={autoStart,alerts,slow};
        const wchar_t *opts[]={L"Запускать с Windows",L"Уведомления 20 / 10 / 5%",L"Опрос раз в 5 мин (выкл. — 1 мин)"};
        for(int i=0;i<3;i++) {
            int y=57+i*34;
            label(23,y+4,273,14,400,hover==6+i?red:light,0,opts[i]);
            box(310,y+6,31,18,9,enabled[i]?red:track);
            box(313+13*enabled[i],y+9,12,12,6,light);
        }
        const wchar_t *modes[]={L"С цифрами",L"С полоской",L"Только цифры",L"Скрыты",L"В строку"};
        label(23,163,175,14,400,light,0,L"Вид у часов");
        box(202,160,142,29,9,hover==9?track:card);
        label(204,160,117,13,400,light,DT_CENTER,modes[tileStyle]);
        label(316,155,22,20,600,red,DT_CENTER,L"›");
        chart(0,24,197); chart(1,198,197);
        box(22,273,171,37,11,hover==11?track:card);
        label(22,279,171,14,400,light,DT_CENTER,L"Панель задач  ↗");
        box(204,273,140,37,11,hover==10?track:card);
        label(204,279,140,15,400,light,DT_CENTER,L"Выйти");
    } else {
        device_card(0); device_card(1);
        wchar_t footer[64];
        if (demo) lstrcpyW(footer,L"Демо · тестовые данные");
        else if (busy) lstrcpyW(footer,L"Обновление…");
        else if (*stamp) wsprintfW(footer,L"Обновлено в %s",stamp);
        else lstrcpyW(footer,L"Ожидание");
        label(23,278,183,13,400,muted,0,footer);
        box(210,272,142,39,12,hover==3?track:card);
        stroke(230,283,again,2,red); stroke(230,283,arrow,2,red);
        label(256,279,90,15,400,busy?muted:light,0,L"Обновить");
    }
}

static void paint(HWND w) {
    PAINTSTRUCT ps;
    HDC dc=BeginPaint(w,&ps);
    int width=px(W),height=px(H);
    canvas=CreateCompatibleDC(dc);
    HBITMAP bm=CreateCompatibleBitmap(dc,2*width,2*height);
    if (canvas && bm) {
        HGDIOBJ prev=SelectObject(canvas,bm);
        SelectObject(canvas,GetStockObject(NULL_PEN));
        SetBkMode(canvas,TRANSPARENT);
        scale*=2; draw(); scale/=2;
        SetStretchBltMode(dc,HALFTONE);
        SetBrushOrgEx(dc,0,0,NULL);
        StretchBlt(dc,0,0,width,height,canvas,0,0,width*2,height*2,SRCCOPY);
        SelectObject(canvas,prev);
    }
    if (bm) DeleteObject(bm);
    if (canvas) DeleteDC(canvas);
    EndPaint(w,&ps);
}

static int hit(int x,int y) {
    if (y<57) return x>=310 ? 2 : x>=264 ? 1 : 4;
    if (settings) {
        if (y>=60 && y<193) return 6+(y-57)/34;
        if (x>=204 && y>=273 && y<312) return 10;
        if (x>=22 && x<=193 && y>=273 && y<312) return 11;
    } else {
        if (y>=272 && y<312 && x>=210) return 3;
        if (y>=65 && y<=153 && values[0].pid==ACB) return 5;
    }
    return 0;
}

static void show_panel(void) {
    if (!pin || !IsWindowVisible(window)) {
        POINT p;
        GetCursorPos(&p);
        MONITORINFO mi={0};
        mi.cbSize=sizeof mi;
        if (GetMonitorInfoW(MonitorFromPoint(p,MONITOR_DEFAULTTONEAREST),&mi))
            SetWindowPos(window,HWND_TOPMOST,mi.rcWork.right-px(W+12),mi.rcWork.bottom-px(H+12),
                         px(W),px(H),SWP_NOACTIVATE);
    }
    ShowWindow(window,SW_SHOW);
    SetForegroundWindow(window);
    repaint();
}
#include "strip.h"

static void act(int id) {
    switch (id) {
    case 1: pin=!pin; break;
    case 2: settings=!settings; break;
    case 3: refresh(0); break;
    case 4:
        ReleaseCapture();
        SendMessageW(window,WM_NCLBUTTONDOWN,HTCAPTION,0);
        break;
    case 5:
        if (busy || consent) return;
        consent=1;
        if (MessageBoxW(window,L"У приёмника 0ACB проверка заряда ненадолго отключит звук и микрофон. "
            L"Не вынимай приёмник до завершения. Проверить один раз?",L"Pulse   /   G435",
            MB_YESNO|MB_ICONWARNING|MB_DEFBUTTON2)==IDYES) refresh(1);
        consent=0;
        break;
    case 6: if (!demo) autoStart=startup(1); break;
    case 7: alerts=!alerts; if (!demo) preferences(1); break;
    case 8: slow=!slow; if (!demo) preferences(1); break;
    case 9: dismiss_hint(); tileStyle=(tileStyle+1)%5; if (tileStyle==STRIP) stripOffset=0; sync_strip(1); update_devices(0,0); if (!demo) preferences(1); break;
    case 11:
        if ((intptr_t)ShellExecuteW(window,L"open",L"ms-settings:taskbar",NULL,NULL,SW_SHOW)<=32)
            MessageBoxW(window,L"Открой Параметры Windows → Персонализация → Панель задач → Другие значки в области уведомлений.",L"Pulse",64);
        break;
    case 10:
        if (busy) { closing=1; ShowWindow(window,SW_HIDE); }
        else DestroyWindow(window);
        return;
    }
    hover=0;
    repaint();
}

static LRESULT CALLBACK procedure(HWND w,UINT m,WPARAM a,LPARAM b) {
    if (restartMessage && m==restartMessage) { tray(1,NULL); return 0; }
    switch (m) {
    case WM_SETTINGCHANGE:
    case WM_THEMECHANGED:
    case WM_DISPLAYCHANGE:
        if (window && note.hWnd && !closing) { sync_strip(1); update_devices(0,0); }
        break;
    case WM_PAINT: paint(w); return 0;
    case WM_ERASEBKGND: return 1;
    case WM_DPICHANGED: {
        RECT *r=(RECT*)b;
        scale=(int)((a&65535)*100/96);
        SetWindowPos(w,NULL,r->left,r->top,px(W),px(H),SWP_NOZORDER|SWP_NOACTIVATE);
        repaint(); return 0;
    }
    case WM_MOUSEMOVE:
    case WM_LBUTTONDOWN: {
        int id=hit(units((short)b),units((short)(b>>16)));
        if (m==WM_LBUTTONDOWN) act(id);
        else if (id!=hover) { hover=id; repaint(); }
        return 0;
    }
    case WM_ACTIVATE:
        if (!(a&65535) && !pin && !consent) ShowWindow(w,SW_HIDE);
        return 0;
    case WM_KEYDOWN:
        if (a==27) { if (settings) act(2); else ShowWindow(w,SW_HIDE); }
        if (a==116) refresh(0);
        return 0;
    case WM_CLOSE: act(10); return 0;
    case WM_DESTROY:
        dismiss_hint();
        if (strip) DestroyWindow(strip);
        if (hint) DestroyWindow(hint);
        update_devices(0,1);
        Shell_NotifyIconW(NIM_DELETE,&note);
        PostQuitMessage(0); return 0;
    case WM_TIMER:
        if (a==STRIP_TIMER) { if (tileStyle==STRIP) sync_strip(0); return 0; }
        if (a==TIP_TIMER) { hint_tick(); return 0; }
        if (a==1 && !stripReady && (!present[0] || !present[1]) && tileStyle!=HIDDEN) update_devices(0,0);
        if (a==1 && (int)(GetTickCount64()/1000)-lastPoll>=(slow?300:60)) refresh(0);
        return 0;
    case WM_POWERBROADCAST: if (a==18) refresh(0); return 1;
    case TRAY: case TRAY+10: case TRAY+11: {
        int id=m==TRAY?0:(int)(m-TRAY)-9;
        UINT event=(UINT)b&0xffff;
        if (event==WM_MOUSEMOVE || event==NIN_POPUPOPEN || event==NIN_POPUPCLOSE) {
            tray_hover(id,event);
            return 0;
        }
        dismiss_hint();
        if (event==WM_LBUTTONUP || event==NIN_SELECT || event==NIN_KEYSELECT) {
            settings=0; show_panel();
        }
        if (event==WM_RBUTTONUP || event==WM_CONTEXTMENU) { settings=1; show_panel(); }
        return 0;
    }
    case READY: finish((int)b); return 0;
    }
    return DefWindowProcW(w,m,a,b);
}

static int run(void) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    HANDLE lock=CreateMutexW(NULL,FALSE,L"Local\\Pulse.Tray.1");
    if (lock && GetLastError()==ERROR_ALREADY_EXISTS) {
        HWND first=FindWindowW(appClass,NULL);
        if (first) PostMessageW(first,TRAY,0,WM_LBUTTONUP);
        return 0;
    }
    const wchar_t *tail=GetCommandLineW();
    while (*tail) ++tail;
    int quiet=0;
    if (tail-GetCommandLineW()>=7) {
        demo=!lstrcmpiW(tail-7,L" --demo");
        quiet=!lstrcmpiW(tail-7,L" --tray");
    }
    DWORD count=GetModuleFileNameW(NULL,exePath,1024);
    if (count && count<1000) wsprintfW(runValue,L"\"%s\" --tray",exePath);
    else exePath[0]=0;
    if (!demo) { preferences(0); autoStart=startup(0); }
    choose_typeface();
    HINSTANCE app=GetModuleHandleW(NULL);
    WNDCLASSW cls={0};
    cls.hInstance=app; cls.lpfnWndProc=procedure; cls.lpszClassName=appClass;
    cls.hCursor=LoadCursorW(NULL,IDC_ARROW);
    cls.hIcon=LoadIconW(app,MAKEINTRESOURCEW(ICON));
    if (!cls.hIcon) cls.hIcon=LoadIconW(NULL,IDI_APPLICATION);
    if (!RegisterClassW(&cls)) return 1;
    window=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST,appClass,L"Pulse",WS_POPUP,
        0,0,W,H,NULL,NULL,app,NULL);
    if (!window) return 2;
    scale=(int)(GetDpiForWindow(window)*100/96);
    int corners=2;
    DwmSetWindowAttribute(window,33,&corners,sizeof corners);
    cls.lpfnWndProc=hint_proc;
    cls.lpszClassName=L"Pulse.ChargeHint";
    if (RegisterClassW(&cls)) {
        hint=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST|WS_EX_NOACTIVATE|WS_EX_TRANSPARENT,
            cls.lpszClassName,L"",WS_POPUP,0,0,1,1,NULL,NULL,app,NULL);
        if (hint) DwmSetWindowAttribute(hint,33,&corners,sizeof corners);
    }
    cls.lpfnWndProc=strip_proc;
    cls.lpszClassName=L"Pulse.TaskbarStrip";
    if (RegisterClassW(&cls)) {
        strip=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST|WS_EX_NOACTIVATE|WS_EX_LAYERED,
            cls.lpszClassName,L"Pulse",WS_POPUP,0,0,1,1,NULL,NULL,app,NULL);
        if (strip) SetTimer(window,STRIP_TIMER,1000,NULL);
    }
    restartMessage=RegisterWindowMessageW(L"TaskbarCreated");
    note.cbSize=sizeof note; note.hWnd=window; note.uID=1;
    note.hIcon=cls.hIcon; note.uCallbackMessage=TRAY;
    if (demo) {
        Reading a={OK,ADF,75,0,3950}, b={OK,RADIO,62,1,0};
        values[0]=a; values[1]=b;
    }
    tray(1,NULL);
    if (!demo) { refresh(0); SetTimer(window,1,5000,NULL); }
    if (!quiet) show_panel();
    MSG msg;
    while (GetMessageW(&msg,NULL,0,0)>0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if (lock) CloseHandle(lock);
    return 0;
}
#ifdef PULSE_CROSS
void start(void) { ExitProcess(run()); }
#else
int WINAPI wWinMain(HINSTANCE app,HINSTANCE prev,LPWSTR args,int show) {
    (void)app; (void)prev; (void)args; (void)show;
    return run();
}
#endif
