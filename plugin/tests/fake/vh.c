/* ViceHook.dll of the fake game: one script, run as a fiber, once a frame. */
#include <windows.h>
#include <stdio.h>
static unsigned char *base; static void *home, *fib; static void (*fn)(void); static ULONGLONG until;
static void WINAPI enter(void *p) { (void)p; fn(); ExitProcess(9); }
__declspec(dllexport) void setBase(void *b) { base = b; }
__declspec(dllexport) void *getGameBase(void) { return base; }
__declspec(dllexport) unsigned getGameVersion(void) { return 1794606036u; }
__declspec(dllexport) void scriptRegister(void *m, void (*f)(void)) { (void)m; fn = f; }
__declspec(dllexport) void scriptWait(unsigned ms) { until = GetTickCount64() + ms; SwitchToFiber(home); }
/* The two natives the plugin asks: the player's number, and the state of that person's phone. */
static unsigned long long name, with, answer; static int phone = -1, wrong;
__declspec(dllexport) void setPhone(int s) { phone = s; }
__declspec(dllexport) int wrongAsks(void) { return wrong; }
__declspec(dllexport) void nativeInit(unsigned long long n) { name = n; with = 0; }
__declspec(dllexport) void nativePush64(unsigned long long v) { with = v; }
__declspec(dllexport) unsigned long long *nativeCall(void) {
    answer = 0;
    if (name == 0x6471F11FF69D8A77ull) answer = 0x1234; else if (name == 0xA0567FFC02A30D36ull && with == 0x1234) answer = (unsigned)phone; else wrong++;
    return &answer; }
__declspec(dllexport) void tick(void) {
    if (!fn) return;
    if (!home) home = ConvertThreadToFiber(0);
    if (!fib) fib = CreateFiber(64 << 10, enter, 0);
    if (GetTickCount64() >= until) SwitchToFiber(fib);
}
