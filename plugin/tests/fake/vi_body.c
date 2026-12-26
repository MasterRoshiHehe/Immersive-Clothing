/* vi_body.asi of the fake game: says that a part of the skin is pressed, anew in every frame, from a thread of its own. */
#include <windows.h>
#include <math.h>
#include <stdlib.h>
typedef unsigned long long u64;
static struct { unsigned point; float x, y, z; } by[600];
static struct { unsigned size; volatile unsigned turn; volatile u64 person, points; unsigned count, used; u64 by; } block = { 40, 0, 0, 0, 0, 0, 0 };
static DWORD WINAPI press(void *p) { (void)p;
    for (;;) { float s = 0.01f * (float)sin(GetTickCount64() * 0.015); block.turn++; MemoryBarrier();
        for (unsigned i = 0; i < 600; i++) { by[i].point = i; by[i].x = by[i].z = 0; by[i].y = -s; }
        MemoryBarrier(); block.turn++; Sleep(3); } }
__declspec(dllexport) void setPress(u64 person, u64 points, unsigned count) { static HANDLE t; block.turn++; MemoryBarrier(); block.points = points; block.count = count; block.used = 600; block.by = (u64)by; block.person = person; MemoryBarrier(); block.turn++; if (!t) t = CreateThread(0, 0, press, 0, 0, 0); }
__declspec(dllexport) void *vi_body_top_press(void) { return &block; }
/* TOPSIZE=1: somebody moves the slider, a step every 0.4 s. */
__declspec(dllexport) float vi_body_top_size(u64 drawable) { static const float all[] = {1, .95f, .85f, .7f, .6f, .5f, .7f, 1.1f, 1.3f, 1}; (void)drawable; return getenv("TOPSIZE") ? all[GetTickCount64() / 400 % 10] : 1; }
