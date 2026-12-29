/* The fake game: a person that wears real clothing files, laid out in memory as the game lays them out, and the
 * runner's refresh of a point buffer. usage: game.exe seconds (file virtual-size drawable)... */
#include <math.h>
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
typedef unsigned char u8; typedef unsigned long long u64;
#define SIZE 0x0B06D000u
u64 *slot_a, *slot_size, *slot_b; void *original(void) { return 0; }
volatile long calls; static struct { u64 at, len; long n; } seen[256]; static int kinds; static u8 *base;
void took(u64 *w, u64 at, u64 len) {
    if (w[0] != 0x1111 || w[1] != 0x2222 || w[2] != 0x3333) { printf("wrong windows\n"); exit(3); }
    calls++;
    for (int i = 0; i < kinds; i++) if (seen[i].at == at && seen[i].len == len) { seen[i].n++; return; }
    if (kinds < 256) { seen[kinds].at = at; seen[kinds].len = len; seen[kinds++].n = 1; }
}
void callback(void);
__asm__(".intel_syntax noprefix\n.text\n.p2align 4\nfilled:\n test rdx,rdx\n jz 1f\n test r8,r8\n jz 1f\n jmp took\n1: ret\n"
    ".fill 256,1,0xCC\n.p2align 4\n.globl callback\ncallback:\n push rsi\n push rdi\n sub rsp,0x48\n mov rdi,rcx\n mov rax,[rip+orig]\n call rax\n mov rsi,rax\n"
    " mov rax,[rdi+0x20]\n test rax,rax\n jz 2f\n mov rax,[rax+0x20]\n test rax,rax\n jz 2f\n mov ecx,[rax+8]\n movzx r8d,word ptr [rax+0xc]\n and r8d,0xfff\n"
    " imul r8,rcx\n mov rdx,[rax+0x18]\n jmp 3f\n2: xor r8d,r8d\n xor edx,edx\n3: mov rax,[rip+slot_a]\n mov rax,[rax]\n mov [rsp+0x28],rax\n"
    " mov rcx,[rip+slot_size]\n mov rcx,[rcx]\n mov [rsp+0x30],rcx\n mov r9,[rip+slot_b]\n mov r9,[r9]\n mov [rsp+0x38],r9\n lea rcx,[rsp+0x28]\n call filled\n nop\n"
    " mov rax,rsi\n add rsp,0x48\n pop rdi\n pop rsi\n ret\n.fill 256,1,0xCC\n.data\norig: .quad original\n.text\n.att_syntax\n");
static u8 *file_p[16], *mem_p[16]; static u64 len_p[16]; static int files;
static u8 *read_all(const char *name, u64 *n) { FILE *f = fopen(name, "rb"); if (!f) { printf("no %s\n", name); exit(2); }
    fseek(f, 0, SEEK_END); *n = ftell(f); rewind(f); u8 *b = malloc(*n); fread(b, 1, *n, f); fclose(f); return b; }
static unsigned *bone_names; static int bones_all;
static u8 bone_of(void *s, unsigned name, int *out) { (void)s; for (int i = 0; i < bones_all; i++) if (bone_names[i] == name) { *out = i; return 1; } return 0; }
/* What vi_body does to a jacket over a top: takes the ties to the game's own cloth sheet out. */
static int untie(u8 *b, u64 n) { int k = 0; for (u64 o = 0; o + 16 <= n; o += 4) { unsigned *v = (unsigned *)(b + o); if (v[3] >> 12 == 0xB2100) { for (int i = 0; i < 4; i++) v[i] &= 0xFFF; k++; } } return k; }
static void *skels[2], *people[2]; static int choosing, asked;
static void *skeleton_of(void *p) { return p == people[1] ? skels[1] : skels[0]; }
static u8 screen_open(void *at, unsigned short n, unsigned name) { asked++; return at && n && name == 0x4CE02008 && choosing; }
/* Where a bone is in the world: her pose, turned and moved as she is. */
static u8 *her_pose; static float her[3];
static u8 bone_place(void *p, unsigned name, float *to) { int i; (void)p; if (!bone_of(0, name, &i)) return 0; float *t = (float *)(her_pose + (bones_all + 1) * 0x30 + i * 0x30) + 4; to[0] = her[0] + cosf(her[2]) * t[0] - sinf(her[2]) * t[1]; to[1] = her[1] + sinf(her[2]) * t[0] + cosf(her[2]) * t[1]; to[2] = t[2]; return 1; }
static void hook(u8 *at, void *to) { at[0] = 0x48; at[1] = 0xB8; *(void **)(at + 2) = to; at[10] = 0xFF; at[11] = 0xE0; }
static void *room(size_t n) { return VirtualAlloc(0, n + 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE); }
static u8 *load(const char *name, u64 virt) {
    FILE *f = fopen(name, "rb"); if (!f) { printf("no %s\n", name); exit(2); }
    fseek(f, 0, SEEK_END); u64 n = ftell(f); rewind(f);
    u8 *v = room(virt), *p = room(n - virt); fread(v, 1, virt, f); fread(p, 1, n - virt, f); fclose(f);
    file_p[files] = malloc(n - virt); memcpy(file_p[files], p, n - virt); mem_p[files] = p; len_p[files++] = n - virt;
    for (u64 o = 0; o + 8 <= virt; o += 8) { u64 *q = (u64 *)(v + o);
        if (*q >= 0x50000000 && *q < 0x50000000 + virt) *q = (u64)v + *q - 0x50000000;
        else if (*q >= 0x60000000 && *q < 0x60000000 + n - virt) *q = (u64)p + *q - 0x60000000; }
    return v;
}
int main(int argc, char **argv) {
    setvbuf(stdout, 0, _IONBF, 0);
    base = VirtualAlloc(0, SIZE, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    u8 *at = base + 0x9B1CC0, *thunk = base + 0x9B1D00; at[0] = 0xE9; *(int *)(at + 1) = (int)(thunk - at - 5);
    thunk[0] = 0xFF; thunk[1] = 0x25; *(void **)(thunk + 6) = (void *)callback;
    slot_a = (u64 *)(base + 0x9E1DAC0); slot_size = slot_a + 1; slot_b = slot_a + 2; *slot_a = 0x1111; *slot_size = 0x2222; *slot_b = 0x3333;
    u64 *person = room(8192), *handler = room(4096), *look = room(4096), *skel = room(4096), *data = room(4096);
    u8 *pieces = room(65536); int n = (argc - 3) / 3; u64 size;
    /* The skeleton and its poses: see person.py. */
    u8 *b = read_all(argv[2], &size); unsigned own = *(unsigned *)b, all = ((unsigned *)b)[1], poses = ((unsigned *)b)[2];
    u8 *rec = room(own * 80), *par = room(own * 2), *mats = room(own * 64), *pose = room(all * 0x62 + 0x60), *q = b + 16;
    memcpy(rec, q, own * 80); q += own * 80; memcpy(par, q, own * 2); q += own * 2; bone_names = (unsigned *)q; bones_all = all; q += all * 4;
    memcpy(mats, q, own * 64); q += own * 64;
    /* As in the game, the matrices that undo each bone's place are at +0x30, and +0x38 holds something else. */
    float *inv = room(own * 64);
    for (unsigned i = 0; i < own; i++) {
        float *m = (float *)(mats + 64 * i), *o = inv + 16 * i, c[3][3], det = 0;
        for (int r = 0; r < 3; r++) for (int s = 0; s < 3; s++) c[r][s] = m[4 * ((r + 1) % 3) + (s + 1) % 3] * m[4 * ((r + 2) % 3) + (s + 2) % 3] - m[4 * ((r + 1) % 3) + (s + 2) % 3] * m[4 * ((r + 2) % 3) + (s + 1) % 3];
        for (int s = 0; s < 3; s++) det += m[s] * c[0][s];
        for (int r = 0; r < 3; r++) for (int s = 0; s < 3; s++) o[4 * r + s] = c[s][r] / det;
        for (int s = 0; s < 3; s++) o[12 + s] = -(m[12] * o[s] + m[13] * o[4 + s] + m[14] * o[8 + s]);
    }
    data[5] = (u64)rec; data[6] = (u64)inv; data[7] = (u64)rec; data[8] = (u64)par; data[14] = own;
    for (unsigned i = 0; i < all; i++) ((short *)(pose + all * 0x60 + 0x30))[i] = i;
    /* The figure that shows clothes: a second person with a skeleton of its own, who wears the very same meshes. */
    u64 *figure = person + 512, *skel2 = room(4096); u8 *pose2 = room(all * 0x62 + 0x60); memcpy(pose2, pose, all * 0x62 + 0x60);
    skels[0] = skel; skels[1] = skel2; people[0] = person; people[1] = figure; hook(base + 0x4E258A0, skeleton_of); hook(base + 0xAAA700, bone_place); her_pose = pose; hook(base + 0x6E5D0, screen_open);
    u64 *list = room(4096), *screens = room(4096); int *turns = room(4096); turns[0] = 0x80000001; turns[1] = 0;
    list[0] = (u64)person; ((int *)list)[2] = 4096; ((int *)list)[3] = 2; list[5] = (u64)turns; ((unsigned *)list)[12] = 0x80000000; *(void **)(base + 0x0ABB6918) = list;
    screens[4] = (u64)list; *(short *)(screens + 5) = 1; *(void **)(base + 0x0999ABD8) = screens;
    person[4] = figure[4] = (u64)data; *((u8 *)person + 0x30) = *((u8 *)figure + 0x30) = 3; *(int *)((u8 *)person + 0x34) = *(int *)((u8 *)figure + 0x34) = 1;
    u8 *bo = base + 0x746E0; bo[0] = 0x48; bo[1] = 0xB8; *(void **)(bo + 2) = bone_of; bo[10] = 0xFF; bo[11] = 0xE0;
    /* WHO=jason or lucia: who is played first; the other one, who wears the very same meshes, is played from 0.3 of the time on. */
    u64 *data2 = room(4096); memcpy(data2, data, 4096); const char *who = getenv("WHO"); u64 lucia = 0x6B13B6B43F959856ull, jason = 0xFBF1DAE41545B75Dull; int other = 0;
    data[12] = who && *who == 'j' ? jason : lucia; if (who) { data2[12] = data[12] == lucia ? jason : lucia; figure[4] = (u64)data2; }
    skel[0] = (u64)pose; skel[3] = (u64)data; skel[0x198 / 8] = (u64)data;
    ((int *)skel)[0x1D0 / 4] = own; ((int *)skel)[0x1D4 / 4] = ((int *)skel)[0x1D8 / 4] = all;
    for (int i = 0; i < n; i++) { if (i == n - 1) *(u8 **)(pieces + i * 0x50 + 48) = load(argv[3 + 3 * i], atoi(argv[4 + 3 * i])) + atoi(argv[5 + 3 * i]); *(u8 **)(pieces + i * 0x50 + 24) = load(argv[3 + 3 * i], atoi(argv[4 + 3 * i])) + atoi(argv[5 + 3 * i]); }
    memcpy(skel2, skel, 4096); skel2[0] = (u64)pose2; figure[0x28 / 8] = (u64)handler; person[0x28 / 8] = (u64)handler; handler[0x150 / 8] = (u64)look; *(int *)((u8 *)look + 0x28) = n - 1; look[0x30 / 8] = (u64)pieces;
    *(void **)(base + 0x0AB56E38) = person;
    HMODULE host = LoadLibraryA("ViceHook.dll"); ((void (*)(void *))GetProcAddress(host, "setBase"))(base);
    void (*tick)(void) = (void *)GetProcAddress(host, "tick");
    HMODULE m = LoadLibraryA("ogc-cloth.asi"); if (!m) { printf("not loaded %lu\n", GetLastError()); return 4; }
    ((void (*)(void))GetProcAddress(m, "ViceHookOnLoad"))();
    /* With PRESS=1 in the surroundings: vi_body is there and presses the skin of the first piece with over 2000 points most of
     * the time. Its writes to the body are left out. */
    void (*setPress)(u64, u64, unsigned) = 0; u64 skin = 0; unsigned skin_n = 0; int pressing = 0;
    if (getenv("PRESS")) { setPress = (void *)GetProcAddress(LoadLibraryA("vi_body.asi"), "setPress");
        for (int i = 0; i < n && !skin; i++) { u64 d = *(u64 *)(pieces + i * 0x50 + 24), l = *(u64 *)(d + 0x50), mo = **(u64 **)l, ge = **(u64 **)(mo + 8), bu = *(u64 *)(ge + 8), dc = *(u64 *)(bu + 0x40); unsigned c = *(unsigned *)(dc + 0x138) >> 10; if (c > 2000) { skin = *(u64 *)(bu + 0x18); skin_n = c; } }
        printf("the skin to press: %u points\n", skin_n); }
    ULONGLONG start = GetTickCount64(), end = start + atoi(argv[1]) * 1000ull, half = start + atoi(argv[1]) * 550ull, off = start + atoi(argv[1]) * 850ull;
    LARGE_INTEGER hz, a, z; QueryPerformanceFrequency(&hz); double most = 0, sum = 0; long ticks = 0, slow = 0; int switched = 0, untied = 0, phone = 0; ULONGLONG since = 0; long calls_out = 0, calls_back = -1, calls_then = 0; double most_out = 0;
    void (*setPhone)(int) = (void *)GetProcAddress(host, "setPhone"); int (*wrong)(void) = (void *)GetProcAddress(host, "wrongAsks");
    while (GetTickCount64() < end) {
        /* A pose a frame, at 60 frames a second. */
        unsigned k = (GetTickCount64() - start) / 16 % poses; memcpy(pose + (all + 1) * 0x30, q + (u64)k * all * 0x30, all * 0x30); memcpy(pose2 + (all + 1) * 0x30, q + (u64)((k + poses / 2) % poses) * all * 0x30, all * 0x30);
        double at_ = (GetTickCount64() - start) / (atoi(argv[1]) * 1000.0); int show = at_ > .15 && at_ < .3; if (show != choosing) { choosing = show; turns[1] = show ? 0x80000005 : 0; printf("%.1f s: figure %s\n", (GetTickCount64() - start) / 1e3, show ? "there" : "gone"); }
        if (setPress && pressing != (at_ > .05 && at_ < .82)) { pressing = !pressing; setPress(pressing, skin, skin_n); printf("%.1f s: press %s\n", (GetTickCount64() - start) / 1e3, pressing ? "on" : "off"); }
        /* The phone is out for a while: half a second after that, nothing may be sent, and afterwards it has to go on. */
        int out = at_ > .5 && at_ < .65; if (out != phone) { phone = out; setPhone(out ? 9 : -1); since = GetTickCount64(); if (!out) printf("while the phone was out: %ld refreshes, %.4f ms of script a frame at most\n", calls - calls_out, most_out); printf("%.1f s: phone %s\n", (GetTickCount64() - start) / 1e3, out ? "out" : "away"); }
        if (phone && GetTickCount64() - since < 500) { calls_out = calls; most_out = 0; } if (!phone && calls_back < 0 && since && GetTickCount64() - since > 3000) { calls_back = calls - calls_then; printf("in 3 s after the phone: %ld refreshes\n", calls_back); } if (phone) calls_then = calls;
        static ULONGLONG marked; if (at_ > .7 && asked >= 0) { asked = -1000000000; keybd_event(0x91, 0, 0, 0); marked = GetTickCount64(); } if (marked && GetTickCount64() - marked > 300) { marked = 0; keybd_event(0x91, 0, 2, 0); }
        /* TRIAL=0.35: Scroll Lock at that part of the time, held for TRIALMS (2500) ms. */
        static ULONGLONG tried; if (getenv("TRIAL") && !tried && at_ > atof(getenv("TRIAL"))) { tried = GetTickCount64(); keybd_event(0x91, 0, 0, 0); printf("%.1f s: trial\n", (GetTickCount64() - start) / 1e3); }
        if (tried > 1 && GetTickCount64() - tried > (getenv("TRIALMS") ? atoi(getenv("TRIALMS")) : 2500)) { tried = 1; keybd_event(0x91, 0, 2, 0); }
        if (who && (!other && at_ > .28 || other == 1 && at_ > .3 || other == 2 && at_ > .48)) { other++; if (other == 2) *(void **)(base + 0x0AB56E38) = figure; else { int m = 0; for (int i = 0; i < files; i++) m += memcmp(file_p[i], mem_p[i], len_p[i]) != 0; printf("%s: files with moved points: %d\n", other == 1 ? "first one played" : "other one played", m); } }
        QueryPerformanceCounter(&a); tick(); QueryPerformanceCounter(&z);
        double ms = (z.QuadPart - a.QuadPart) * 1e3 / hz.QuadPart; sum += ms; ticks++; if (ms > most) most = ms; if (phone && ms > most_out) most_out = ms; if (ms > 1) slow++;
        /* She falls 2.4 m every 4 s, and climbs up again. */
        { double t = (GetTickCount64() - start) % 4000 / 1e3; *(float *)((u8 *)person + 0x78) = 100 - (t < .7 ? 4.9 * t * t : t < 1.7 ? 2.4 : 2.4 * (4 - t) / 2.3); }
        /* She runs in a circle of 4 m, 3 m/s, looking where she goes, over the edge of a part of the world. */
        { double w = .75 * (GetTickCount64() - start) / 1e3; her[0] = 32 * 7 + 4 * cos(w); her[1] = 100 + 4 * sin(w); her[2] = w; float *m = (float *)((u8 *)person + 0x40); short part = her[0] >= 32 * 7 ? 7 : 6; m[0] = cosf(her[2]); m[1] = sinf(her[2]); m[4] = -m[1]; m[5] = m[0]; m[12] = her[0] - 32 * part; m[13] = her[1] - 96; ((short *)m)[30] = part; ((short *)m)[31] = 3; }
        Sleep(12); if (GetTickCount64() > half) *(int *)((u8 *)look + 0x28) = n;
        if (!untied && !who && GetTickCount64() > start + atoi(argv[1]) * 350ull) { for (int i = 0; i < files; i++) { untie(file_p[i], len_p[i]); untied += untie(mem_p[i], len_p[i]); } printf("untied %d points\n", untied); untied |= 1 << 30; }
        if (!switched && GetTickCount64() > off) { switched = 1; int moved = 0; for (int i = 0; i < files; i++) moved += memcmp(file_p[i], mem_p[i], len_p[i]) != 0;
            printf("files with moved points before switching off: %d of %d\n", moved, files);
            FILE *f = fopen("ogc-cloth/ogc-cloth.ini", "w"); fprintf(f, "enabled=0\n"); fclose(f); } }
    int back = 0; for (int i = 0; i < files; i++) back += memcmp(file_p[i], mem_p[i], len_p[i]) == 0;
    for (int i = 0; i < files; i++) { u64 f = 0, l = 0, k = 0; for (u64 o = 0; o < len_p[i]; o++) if (file_p[i][o] != mem_p[i][o]) { if (!k) f = o; l = o; k++; } if (k) printf("file %d at %llx: %llu bytes differ, %llu to %llu of %llu\n", i, (u64)mem_p[i], k, f, l, len_p[i]); }
    printf("after switching off, files with their own points: %d of %d\n", back, files);
    printf("the script's turn: %.3f ms on average, %.2f at most, %ld of %ld over 1 ms\n", sum / ticks, most, slow, ticks);
    printf("wrong native calls %d\n", wrong());
    printf("refresh calls %ld, of %d ranges\n", calls, kinds);
    for (int i = 0; i < kinds; i++) printf("  %llx %llu: %ld\n", seen[i].at, seen[i].len, seen[i].n);
    fflush(stdout); ExitProcess(0);
}
