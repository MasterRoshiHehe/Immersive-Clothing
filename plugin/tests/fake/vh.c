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
/* The natives the plugin asks: the player's number, and the state of that person's phone. */
static unsigned long long name, with[5], answer[16]; static int phone = -1, wrong, given;
__declspec(dllexport) void setPhone(int s) { phone = s; }
__declspec(dllexport) int wrongAsks(void) { return wrong; }
__declspec(dllexport) void nativeInit(unsigned long long n) { name = n; given = 0; }
__declspec(dllexport) void nativePush64(unsigned long long v) { if (given < 5) with[given++] = v; }
__declspec(dllexport) unsigned long long *nativeCall(void) {
    /* As in the game: a person's handle has two halves, and without both there is no phone. */
    answer[0] = answer[1] = 0;
    if (name == 0x6471F11FF69D8A77ull && !given) { answer[0] = 0x1234; answer[1] = 0x5678; }
    else if (name == 0xA0567FFC02A30D36ull) { int ok = given == 2 && with[0] == 0x1234 && with[1] == 0x5678; answer[0] = (unsigned)(ok ? phone : -1); wrong += !ok; }
    else if (name == 0xE2DA35F466854298ull) wrong += !(given == 5 && with[0] == 0x1234 && with[1] == 0x5678);
    else wrong++;
    return answer; }
__declspec(dllexport) void tick(void) {
    if (!fn) return;
    if (!home) home = ConvertThreadToFiber(0);
    if (!fib) fib = CreateFiber(64 << 10, enter, 0);
    if (GetTickCount64() >= until) SwitchToFiber(fib);
}
