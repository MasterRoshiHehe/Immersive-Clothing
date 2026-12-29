#!/bin/bash
# builds the fake game around the plugin and runs it in Wine: run.sh folder seconds file virtual-size ...
set -e; here=$(dirname "$(realpath "$0")"); to=$1; shift; mkdir -p "$to"
x86_64-w64-mingw32-gcc -O1 -shared -o "$to/ViceHook.dll" "$here/vh.c"; x86_64-w64-mingw32-gcc -O1 -o "$to/game.exe" "$here/game.c"
x86_64-w64-mingw32-gcc -O1 -shared -o "$to/vi_body.asi" "$here/vi_body.c"
cp "$here/../../target/x86_64-pc-windows-gnu/release/ogc_cloth.dll" "$to/ogc-cloth.asi"
cd "$to"; env -i HOME=/tmp PATH=/usr/bin:/bin WINEPREFIX=${WINEPREFIX:-/tmp/wp} WINEDEBUG=-all ${WHO:+WHO=$WHO} ${PRESS:+PRESS=1} ${TOPSIZE:+TOPSIZE=1} ${TRIAL:+TRIAL=$TRIAL} ${TRIALMS:+TRIALMS=$TRIALMS} timeout 110 /usr/lib/wine/wine64 game.exe "$@"
