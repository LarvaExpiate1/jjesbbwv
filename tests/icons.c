#include <stdio.h>
#include <assert.h>
#include "../src/glyph.h"

static uint32_t pixels[MAX_ICON*MAX_ICON];
static void check(int n,int device,int style,int value,int charging,int pale) {
    render_tile(pixels,n,device,style,value,charging,pale);
    int empty=0, partial=0, visible=0;
    for(int i=0;i<n*n;i++) {
        uint32_t p=pixels[i],a=p>>24;
        if (!a) empty++;
        if (a && a<255) partial++;
        if (a>90) visible++;
        for(int shift=0;shift<24;shift+=8) assert(((p>>shift)&255u)<=a);
    }
    assert(empty>n*n/5 && partial && visible>n*n/30);
    assert(!pixels[0] && !pixels[n-1] && !pixels[n*(n-1)] && !pixels[n*n-1]);
}
int main(void) {
    const int sizes[]={16,20,24,28,32,40,48,64};
    for(int d=0;d<=1;d++) for(int style=0;style<HIDDEN;style++) {
        for(int v=-1;v<=100;v++) check(16,d,style,v,0,v%2==0);
        for(int k=0;k<8;k++) {
            check(sizes[k],d,style,d?35:44,0,1);
            check(sizes[k],d,style,100,1,0);
            check(sizes[k],d,style,-1,0,0);
        }
    }
    puts("Pulse: alpha, theme, offline and DPI tests passed");
}
