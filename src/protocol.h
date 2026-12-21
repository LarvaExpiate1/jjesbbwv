#ifndef PULSE_PROTOCOL_H
#define PULSE_PROTOCOL_H
#include <stdint.h>
#include <stddef.h>

enum { ADF = 0x0adf, ACB = 0x0acb, JIELI = 0x4155, RADIO = 0xf5f7, CABLE = 0xf5f6 };
enum { OK, MISSING, SILENT, MANUAL, UNAVAILABLE, BUSY, UNKNOWN_LAYOUT, RESTORE_FAILED };
typedef struct {
    int state, pid, level, charging, mv;
} Reading;

static int supported(unsigned vid, unsigned pid) {
    return (vid == 0x046d && (pid == ADF || pid == ACB)) ||
           (vid == 0x3554 && (pid == RADIO || pid == CABLE)) ||
           (vid == 0x4c4a && pid == JIELI);
}

static int layout(int pid, int page, int usage, int in, int out, int feature) {
    switch (pid) {
    case RADIO: case CABLE:
        return page == 0xff02 && usage == 2 && in == 17 && out == 17;
    case ADF: return page == 0xff00 && in == 65 && out == 65;
    case ACB: return page == 0xffc0 && usage == 1 && in >= 2 && in <= 64 && out == 515 && feature == 64;
    default: return 0;
    }
}

// Approximation for a resting cell. A charging cable can bias it upwards.
static int estimate(int mv) {
    static const int voltage[] = {3400,3500,3600,3700,3750,3800,3900,4000,4100,4200};
    static const int percent[] = {0,5,15,35,45,55,70,80,90,100};
    if (mv < 2500 || mv > 4600) return -1;
    if (mv <= 3400) return 0;
    for (int i=1; i<10; ++i) {
        if (mv > voltage[i]) continue;
        int span = voltage[i] - voltage[i-1];
        return percent[i-1] + ((mv-voltage[i-1])*(percent[i]-percent[i-1])+span/2)/span;
    }
    return 100;
}

static uint16_t xmodem(const uint8_t *p, size_t n) {
    uint16_t crc=0;
    for (size_t i=0; i<n; ++i) {
        crc ^= (uint16_t)p[i] << 8;
        for (int k=0; k<8; ++k) crc = (uint16_t)((crc << 1) ^ ((crc & 32768) ? 0x1021 : 0));
    }
    return crc;
}

// Report 0 is the Windows prefix, outside the 64-byte frame.
static int pack_adf(uint8_t out[65], uint8_t op, const uint8_t *body, int len) {
    if (len < 1 || len > 60) return 0;
    for (int i=0; i<65; ++i) out[i]=0;
    out[1]=op; out[2]=(uint8_t)len;
    for (int i=0; i<len; ++i) out[i+5]=body[i];
    uint16_t sum=xmodem(out+1,64);
    out[3]=(uint8_t)sum; out[4]=(uint8_t)(sum>>8);
    return 1;
}

static int voltage_reply(const uint8_t *p, int n) {
    for (int i=0; i+7<=n; ++i) {
        if (p[i]==7 && !p[i+1] && p[i+2]==6 && (p[i+3]&128) && !p[i+4]) {
            int mv=p[i+5]+256*p[i+6];
            if (estimate(mv)>=0) return mv;
        }
    }
    return 0;
}

static int mouse_request(uint8_t q[17], int cmd) {
    if (cmd!=3 && cmd!=4) return 0;
    for (int i=0; i<17; i++) q[i]=0;
    q[0]=8; q[1]=(uint8_t)cmd; q[16]=(uint8_t)(0x55-8-cmd);
    return 1;
}

static int mouse_reply(const uint8_t *p, int n, int cmd) {
    if (n!=17 || p[0]!=8 || p[1]!=cmd || p[2]!=0) return 0;
    int sum=0, data=0;
    for (int i=0;i<17;i++) {
        sum+=p[i];
        if (i>=3 && i<16) data|=p[i];
    }
    if ((sum&255)!=0x55 || !data) return 0; // invalid checksum or request echo
    if (cmd==3) return p[6]<=1;
    return cmd==4 && p[6]<=100 && p[7]<=1;
}

static int threshold(int pct) {
    return pct<=5 ? 5 : pct<=10 ? 10 : pct<=20 ? 20 : 0;
}

typedef struct { unsigned time; int pct; } Sample;
typedef struct { Sample v[96]; int n, lastAlert; } History;

static int record_level(History *h, Reading r, unsigned now) {
    if (r.state!=OK) return 0;
    int band=threshold(r.level);
    if (r.charging || r.level>22) h->lastAlert=0;
    if (h->n) {
        Sample *s=&h->v[h->n-1];
        if (now<s->time || now-s->time>1800 || r.level>s->pct+2 || r.charging) h->n=0;
    }
    if (!r.charging && (!h->n || now-h->v[h->n-1].time>=300)) {
        if (h->n==96) {
            for (int i=1;i<96;i++) h->v[i-1]=h->v[i];
            h->n--;
        }
        h->v[h->n].pct=r.level;
        h->v[h->n++].time=now;
    }
    if (!r.charging && band && (!h->lastAlert || band<h->lastAlert)) {
        h->lastAlert=band;
        return band;
    }
    return 0;
}

static int remaining_minutes(const History *h) {
    if (h->n<2) return -1;
    Sample a=h->v[0], b=h->v[h->n-1];
    if (b.time-a.time<1800 || a.pct-b.pct<3) return -1;
    return (int)((b.time-a.time)*b.pct/(60*(a.pct-b.pct)));
}
#endif
