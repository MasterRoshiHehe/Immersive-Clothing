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
__declspec(dllexport) void tick(void) {
    if (!fn) return;
    if (!home) home = ConvertThreadToFiber(0);
    if (!fib) fib = CreateFiber(64 << 10, enter, 0);
    if (GetTickCount64() >= until) SwitchToFiber(fib);
}
