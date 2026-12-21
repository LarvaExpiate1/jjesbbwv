// Render only built-in demo samples on an in-memory surface. No desktop capture.
#include "../src/pulse.c"
#include <stdio.h>
#include <stdlib.h>
#include <assert.h>

static void save_bmp(const char *file, uint32_t *data, int w, int h) {
    BITMAPFILEHEADER header={0};
    BITMAPINFOHEADER info={0};
    info.biSize=sizeof info; info.biWidth=w; info.biHeight=-h;
    info.biPlanes=1; info.biBitCount=32;
    header.bfType=0x4D42;
    header.bfOffBits=sizeof header+sizeof info;
    header.bfSize=header.bfOffBits+w*h*4;
    FILE *f=NULL;
    assert(fopen_s(&f,file,"wb")==0 && f);
    fwrite(&header,sizeof header,1,f);
    fwrite(&info,sizeof info,1,f);
    fwrite(data,4,w*h,f);
    fclose(f);
}
int main(void) {
    choose_typeface();
    wprintf(L"Pulse font: %ls\n",typeface);
    Reading h={OK,ADF,41,0,3730}, m={OK,RADIO,35,0,0};
    values[0]=h; values[1]=m;
    HDC dc=CreateCompatibleDC(NULL);
    assert(dc);
    for(int factor=1;factor<=2;factor++) {
        int width=STRIP_W*factor,height=STRIP_H*factor;
        uint32_t *data=calloc(width*height,sizeof(uint32_t));
        assert(data);
        for(int pale=0;pale<=1;pale++) {
            assert(strip_render(dc,width,height,pale,data));
            int visible[2]={0,0},space=0;
            for(int i=0;i<width*height;i++) {
                uint32_t alpha=data[i]>>24;
                if (alpha>100) visible[(i%width)>=width/2]++;
                if (alpha<8) space++;
                unsigned tint=(255-alpha)*(pale?242:27)/255;
                data[i]=(data[i]&0xffffff)+0x010101*tint;
            }
            assert(visible[0]>65 && visible[1]>65 && space>width*height/2);
            if (factor==1) save_bmp(pale?"out/light.bmp":"out/dark.bmp",data,width,height);
        }
        free(data);
    }
    WNDCLASSW wc={0};
    wc.hInstance=GetModuleHandleW(NULL); wc.lpfnWndProc=hint_proc; wc.lpszClassName=L"Pulse.HintTest";
    assert(RegisterClassW(&wc));
    hint=CreateWindowExW(WS_EX_TOOLWINDOW,wc.lpszClassName,L"",WS_POPUP,0,0,SUMMARY_W,TIP_H,NULL,NULL,wc.hInstance,NULL);
    assert(hint);
    target=0;
    uint32_t *pixels=NULL;
    HBITMAP frame=surface32(SUMMARY_W,TIP_H,&pixels);
    assert(frame && pixels);
    HGDIOBJ old=SelectObject(dc,frame);
    SendMessageW(hint,WM_PRINTCLIENT,(WPARAM)dc,PRF_CLIENT);
    GdiFlush();
    int ink[2]={0,0};
    for(int i=0;i<SUMMARY_W*TIP_H;i++) {
        if ((pixels[i]&255)>110) ink[(i/SUMMARY_W)>=TIP_H/2]++;
    }
    assert(ink[0]>35 && ink[1]>35);
    save_bmp("out/hint.bmp",pixels,SUMMARY_W,TIP_H);
    SelectObject(dc,old); DeleteObject(frame); DeleteDC(dc);
    DestroyWindow(hint);
    wc.lpfnWndProc=strip_proc; wc.lpszClassName=L"Pulse.StripTest";
    assert(RegisterClassW(&wc));
    strip=CreateWindowExW(WS_EX_NOACTIVATE|WS_EX_LAYERED|WS_EX_TOOLWINDOW,wc.lpszClassName,L"",WS_POPUP,0,0,1,1,NULL,NULL,wc.hInstance,NULL);
    RECT area={0,0,STRIP_W,STRIP_H};
    assert(strip && paint_strip(area));
    DestroyWindow(strip);
    return 0;
}
