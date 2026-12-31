#!/bin/bash
# render.sh soir|aube|shared: every layer of one light, or the pictures both lights share, one Blender after the other.
# BLENDER names the Blender to use. The renders go to blender/out.
set -e
cd "$(dirname "$0")/blender"
L=$1
run() { "${BLENDER:-blender}" -b --factory-startup --python-exit-code 1 --python layers.py -- "$@"; }
case $L in
soir | aube)
    S="w=2560 light=$L"
    run "accueil $S layers=full,empty,ground,lamps,ship,steam border=1 spp=56 out=$L/home"
    run "rampe $S layers=full,empty,ground,lamps,ship,steam border=1 spp=56 out=$L/ramp" \
        "rampe $S layers=prints prints=neutral spp=56 out=$L/ramp-prints" \
        "rampe $S ramp=0 layers=ship border=1 spp=56 out=$L/ramp-closed" \
        "rampe $S ramp=0 fire=1 layers=ship border=1 spp=56 out=$L/ramp-fire"
    run "attente $S crates=0 layers=full spp=56 out=$L/waiting" "attente $S layers=crate0,crate1 spp=56 out=$L/waiting-crates"
    run "demande $S layers=full,empty,ground,lamps,ship,steam border=1 spp=48 out=$L/landing" \
        "demande $S fire=0 layers=ship border=1 spp=48 out=$L/landing-nofire"
    run "route $S pair=0 layers=full spp=64 out=$L/flight" \
        "route $S pair=0 head=0 layers=ground,empty,ship border=1 spp=64 out=$L/flight0" \
        "route $S pair=0 layers=flat,bank,creek spp=64 out=$L/flat" \
        "arrive $S layers=full,terrace spp=56 out=$L/arrival"
    ;;
shared)
    run "jet out=shared/jet" "jet above=1 out=shared/jet-above" \
        "dust light=soir w=2560 heaps=near layers=dust spp=48 out=shared/dust-near" \
        "dust light=soir w=2560 heaps=far layers=dust spp=48 out=shared/dust-far"
    ;;
*)
    echo "usage: render.sh soir|aube|shared" >&2
    exit 64
    ;;
esac
