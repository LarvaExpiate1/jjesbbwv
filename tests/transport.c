// Exercise the exact device transaction paths with deterministic fake I/O.
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "../src/protocol.h"
#define PULSE_FAKE_IO
typedef void *HANDLE;
typedef uint64_t ULONGLONG;
typedef uint32_t DWORD;
static uint8_t last[515];
static int mousePct=64, onPower=1;
static int writes, silence, unlinked, failExit;
static ULONGLONG mockClock;
static ULONGLONG GetTickCount64(void) { return mockClock++; }
static void Sleep(int ms) { mockClock+=ms; }
static int transfer(HANDLE h,int send,uint8_t *p,int n,DWORD wait) {
    (void)h; (void)wait;
    if (send) {
        assert(n==17 || n==65 || n==515);
        memcpy(last,p,n);
        writes++;
        return n;
    }
    if (silence) return 0;
    memset(p,0,n);
    if (n==17) {
        p[0]=8; p[1]=last[1]; p[5]=2;
        p[6]=(uint8_t)(p[1]==3 ? !unlinked : mousePct);
        p[7]=(uint8_t)(p[1]==4 && onPower);
        p[16]=0x55;
        for (int j=0;j<16;j++) p[16]-=p[j];
    } else if (n==65) {
        if (last[1]!=128 || last[11]!=0x31) return 0;
        const uint8_t data[]={7,0,6,133,0,160,15};
        memcpy(p+12,data,sizeof data);
    } else {
        assert(n==8 && last[0]==6);
        if (last[1]==8 && failExit) return 0;
        p[0]=6; p[1]=90;
    }
    return n;
}
static int HidD_GetFeature(HANDLE h,uint8_t *p,int n) {
    (void)h;
    assert(n==64 && p[0]==6);
    if (last[1]==1) { p[1]=255; return 1; }
    p[1]=80; p[2]=73;
    if (last[10]==0xe3) {
        p[9]=2; p[11]=0xe3; p[12]=(uint8_t)!unlinked;
    } else {
        assert(last[11]==0x31);
        p[9]=7; p[11]=6; p[12]=130; p[14]=0x32; p[15]=16;
    }
    return 1;
}
#include "../src/hid.h"
int main(void) {
    Reading r={SILENT,RADIO,0,0,0};
    read_mouse(NULL,&r);
    assert(r.state==OK && r.level==64 && r.charging==1 && writes==2);
    mousePct=35; onPower=0;
    read_mouse(NULL,&r);
    assert(r.level==35 && r.charging==0);
    onPower=1;
    read_mouse(NULL,&r);
    assert(r.level==35 && r.charging==1);
    writes=0; r.state=SILENT; unlinked=1;
    read_mouse(NULL,&r);
    assert(r.state==SILENT && writes==1);
    writes=0;
    assert(read_acb(NULL,8)==0 && writes==3 && last[1]==8);
    writes=unlinked=0;
    assert(read_acb(NULL,8)==4146 && writes==4 && last[1]==8);
    failExit=1;
    assert(read_acb(NULL,8)==-1);
    failExit=writes=0;
    assert(read_adf(NULL)==4000 && writes==8 && last[1]==0x85 && last[5]==2);
    silence=1; writes=0;
    assert(read_acb(NULL,8)==-1 && writes==2 && last[1]==8);
    assert(read_adf(NULL)==0 && last[1]==0x85 && last[5]==2);
    puts("Pulse: simulated receiver, timeout and cleanup tests passed");
}
