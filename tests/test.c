#include "../src/protocol.h"
#include <assert.h>
#include <stdio.h>
static void seal(uint8_t *p) {
    p[16]=0x55;
    for(int i=0;i<16;i++) p[16]-=p[i];
}
int main(void) {
    assert(supported(0x3554,RADIO) && supported(0x046d,ACB) && !supported(0x3554,ACB));
    assert(layout(ADF,0xff00,1,65,65,0) && !layout(ADF,1,1,65,65,0));
    assert(layout(ACB,0xffc0,1,8,515,64) && !layout(ACB,0xffc0,1,8,64,64));
    assert(layout(CABLE,0xff02,2,17,17,0) && !layout(RADIO,0xff03,2,17,17,0));
    uint8_t q[65], one=1;
    assert(xmodem((const uint8_t*)"123456789",9)==0x31c3);
    assert(pack_adf(q,0x84,&one,1) && q[0]==0 && q[1]==0x84 && q[2]==1 && q[5]==1);
    int sum=q[3]+q[4]*256;
    q[3]=q[4]=0;
    assert(sum==xmodem(q+1,64) && !pack_adf(q,0x80,&one,61));
    uint8_t reply[]={6,80,73,1,0,0,0,0,0,7,0,6,130,0,50,16};
    assert(voltage_reply(reply,16)==4146 && !voltage_reply(reply,15));
    reply[15]=0;
    assert(!voltage_reply(reply,16));
    assert(estimate(3735)==42 && estimate(3744)==44);
    assert(estimate(210)==-1 && estimate(3800)==55 && estimate(4250)==100);
    for(int i=2501;i<=4600;i++) assert(estimate(i)>=estimate(i-1));
    assert(mouse_request(q,3) && q[16]==0x4a && !mouse_reply(q,17,3));
    q[5]=1; q[6]=1; seal(q);
    assert(mouse_reply(q,17,3) && !mouse_reply(q,17,4));
    assert(mouse_request(q,4) && q[16]==0x49 && !mouse_reply(q,17,4));
    q[5]=2;
    for(int i=0;i<=101;i++) for(int c=0;c<=2;c++) {
        q[6]=(uint8_t)i; q[7]=(uint8_t)c; seal(q);
        assert(mouse_reply(q,17,4)==(i<=100 && c<=1));
        q[16]^=1;
        assert(!mouse_reply(q,17,4) && !mouse_reply(q,16,4));
    }
    History h={0};
    Reading r={OK,RADIO,20,0,0};
    assert(record_level(&h,r,0)==20 && !record_level(&h,r,300));
    r.level=10;
    assert(record_level(&h,r,1800)==10 && remaining_minutes(&h)==30);
    r.level=3;
    assert(record_level(&h,r,2100)==5);
    r.charging=1;
    assert(!record_level(&h,r,2200) && remaining_minutes(&h)==-1);
    r.charging=0; r.level=90;
    for(unsigned i=0;i<150000;i+=300) record_level(&h,r,i);
    assert(h.n==96 && remaining_minutes(&h)==-1);
    puts("Pulse: protocol, bounds, notifications and discharge tests passed");
}
