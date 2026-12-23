* Buck converter 12 V to 5 V, 200 kHz, 1 A, shared by both circuits of this folder.
* Its input capacitor has 5 mOhm and 2 nH: this voltage drives the emissions.
Ccin vin c1 10u
Rcin c1 c2 5m
Lcin c2 0 2n
VG drive 0 pulse(0 5 0 20n 20n 2.28u 5u)
S1 vin sw drive 0 swmod
D1 0 sw dmod
L1 sw out 33u
C1 out 0 47u
RL out 0 5
.model swmod sw(vt=2.5 vh=1 ron=0.05 roff=1meg)
.model dmod d(is=1e-9 n=1.5 cjo=100p)
