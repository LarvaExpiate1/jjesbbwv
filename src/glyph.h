#ifndef PULSE_GLYPH_H
#define PULSE_GLYPH_H
#include <stdint.h>

// 16 logical pixels at 16 units per pixel. Sample each destination pixel
// at 8x8 positions, so all strokes have coverage on fractional DPI scales.
enum { COMBINED, SYMBOL, DIGITS, HIDDEN, MAX_ICON=64 };
static int disc(int x,int y,int r) { return x*x+y*y<=r*r; }
static int capsule(int x,int y,int x1,int y1,int x2,int y2,int r) {
    int dx=x<x1?x1-x:(x>x2?x-x2:0);
    int dy=y<y1?y1-y:(y>y2?y-y2:0);
    return disc(dx,dy,r);
}

// Single-stroke numerals on a 3 x 6 grid with rounded terminals.
static int numeral(int d,int x,int y) {
    static const int8_t paths[10][24]={
        {12,0,36,0,48,13,48,83,36,96,12,96,0,83,0,13,12,0,-1},
        {1,18,24,0,24,96,-1},
        {0,12,12,0,36,0,48,13,48,32,0,86,0,96,48,96,-1},
        {0,0,48,0,19,44,36,44,48,57,48,83,36,96,10,96,0,86,-1},
        {39,96,39,0,0,60,0,65,51,65,-1},
        {48,0,2,0,0,42,34,42,48,56,48,82,34,96,10,96,0,86,-1},
        {46,6,35,0,14,0,0,18,0,82,13,96,35,96,48,83,48,56,35,43,13,43,0,56},
        {0,0,48,0,13,96,-1},
        {13,46,0,33,0,13,12,0,36,0,48,13,48,33,35,46,13,46,-1},
        {2,90,13,96,34,96,48,78,48,14,35,0,13,0,0,13,0,40,13,53,35,53,48,40}
    };
    if (x < -11 || x>62 || y < -11 || y>107) return 0;
    if (d==8 && y>46) y=96-y;
    const int8_t *p=paths[d];
    for (int j=2;j<24 && p[j]>=0;j+=2) {
        int u=x-p[j-2],v=y-p[j-1];
        int dx=p[j]-p[j-2],dy=p[j+1]-p[j-1];
        int len=dx*dx+dy*dy, t=u*dx+v*dy;
        if (t<0) { if (disc(u,v,10)) return 1; }
        else if (t>len) { if (disc(u-dx,v-dy,10)) return 1; }
        else {
            int cross=u*dy-v*dx;
            if (cross*cross<=100*len) return 1;
        }
    }
    return 0;
}
static int value_shape(int pct,int x,int y) {
    if (pct<0) return capsule(x,y,-24,48,24,48,9);
    if (pct==100) {
        if (x < -38) return capsule(x,y,-54,0,-54,96,8);
        int ax=x<15?x+11:x-41;
        return capsule(ax,y,0,10,0,86,24) && !capsule(ax,y,0,10,0,86,8);
    }
    if (pct<10) return numeral(pct,x+24,y);
    return x<0 ? numeral(pct/10,x+72,y) : numeral(pct%10,x-24,y);
}

// Output classes: 0 transparent, 1 adaptive ink, 2 device accent.
static int icon_sample(int device,int style,int pct,int x,int y) {
    int u=x-128,a=u<0?-u:u;
    if (style==DIGITS) {
        if (value_shape(pct,u*4/5,(y-56)*2/3)) return 1;
        return capsule(x,y,96,device?234:15,160,device?234:15,11)?2:0;
    }
    if (style==SYMBOL) {
        if (device) {
            if (capsule(a,y,0,78,12,135,65) && !capsule(a,y,0,78,12,135,43)) return 1;
            if (a<11 && y>=41 && y<=83) return 2;
            if (a<66 && y>=97 && y<=113) return 1;
        } else {
            if (y<=117 && disc(u,y-117,110) && !disc(u,y-117,87)) return 1;
            if (capsule(a,y,84,124,95,174,21)) return 1;
        }
        if (pct<0) return capsule(x,y,105,231,151,231,8);
        if (pct>0 && capsule(x,y,38,231,38+180*pct/100,231,11)) return 2;
        if (capsule(x,y,38,231,218,231,6)) return 3;
        return 0;
    }
    if (device) {
        if (a<=10 && y>=12 && y<60) return 2;
        if (capsule(a,y,0,83,40,167,80) && !capsule(a,y,0,83,40,167,62)) return 1;
        if (a<91 && y>=48 && y<64) return 1;
    } else {
        if (y<131 && disc(u,y-128,116) && !disc(u,y-128,94)) return 1;
        if (capsule(a,y,109,130,112,208,15)) return y>184?2:1;
    }
    return value_shape(pct,u,y-104);
}
static void render_tile(uint32_t *out,int size,int device,int style,int pct,int charging,int pale) {
    uint32_t base=pale?0x15171cu:0xf6f8ffu;
    uint32_t accent=pale?0xd51931u:0xff575eu;
    if (pct<0) accent=base;
    else if (charging) accent=pale?0x007849u:0x4ce5a0u;
    else if (pct<=20) base=accent;
    if (size<1 || size>MAX_ICON || pct>100 || pct< -1) return;
    for(int row=0;row<size;row++) for(int col=0;col<size;col++) {
        unsigned r=0,g=0,b=0,alpha=0;
        for(int sy=0;sy<8;sy++) for(int sx=0;sx<8;sx++) {
            int x=(col*256+sx*32+16)/size, y=(row*256+sy*32+16)/size;
            int role=icon_sample(device,style,pct,x,y);
            if (!role) continue;
            uint32_t rgb=role==2?accent:base;
            unsigned opacity=role==3?60u:(pct<0?145u:255u);
            alpha+=opacity;
            r+=((rgb>>16)&255)*opacity; g+=((rgb>>8)&255)*opacity; b+=(rgb&255)*opacity;
        }
        out[row*size+col]=((alpha+32)/64<<24) | ((r+8160)/16320<<16) |
                           ((g+8160)/16320<<8) | ((b+8160)/16320);
    }
}
#endif
