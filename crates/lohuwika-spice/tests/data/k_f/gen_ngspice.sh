#!/bin/sh
# LoHuWiKa#331: ngspice reference tables for the K and F tests
# (crates/lohuwika-spice/tests/netlist_k_f.rs).
# Run in this folder: sh gen_ngspice.sh (needs ngspice on the PATH).
# Tight tolerances, so the reference error is far below the 1 % limit. `.tran` keeps the
# step of the netlist as the largest step. `.ac` writes real and imaginary part of v(b).
set -e
ref() { # netlist, vectors, output
    net=$1 vecs=$2 out=$3
    cmd=$(grep -i '^\.\(tran\|ac\)' "$net")
    echo "# ngspice $(ngspice -v | sed -n 's/.*ngspice-\([0-9]*\).*/\1/p'), $net, $cmd" > "$out"
    sed "s|^\.end\$|.options reltol=1e-6 abstol=1e-15 vntol=1e-12 chgtol=1e-18\n.control\nrun\nset wr_singlescale\nset wr_vecnames\noption numdgt=10\nwrdata ref.tmp.txt $vecs\n.endc\n.end|" "$net" > ref.tmp.cir
    ngspice -b ref.tmp.cir > /dev/null
    cat ref.tmp.txt >> "$out"
    rm -f ref.tmp.cir ref.tmp.txt
}
ref k.cir "v(b) i(la) i(lv)" k.ngspice.txt
ref f.cir "v(b) i(vs)" f.ngspice.txt
ref k_ac.cir "v(b)" k_ac.ngspice.txt
ref f_ac.cir "v(b)" f_ac.ngspice.txt
