#!/bin/sh
# LoHuWiKa#222: ngspice reference of the reverse breakdown knee (tests/diode_nbv.rs).
# Run in this folder: sh gen_ngspice.sh (needs ngspice on the PATH).
# The engine thermal voltage is 0.02585 V. ngspice 47 has k = 1.38064852e-23 J/K and
# q = 1.6021766208e-19 C (src/include/ngspice/const.h): kT/q = 0.02585 V at
# T = 299.976895261 K = 26.826895261 degC. `.temp` = `tnom`, so no temperature scaling.
# Tight tolerances, so that ngspice stops on the curve. gmin stays at its default 1e-12 S,
# which the engine puts across a diode as well.
set -e
out=knee.ngspice.txt
sed "s|^\.dc|.options reltol=1e-7 vntol=1e-12 abstol=1e-15\n.temp 26.826895261\n.options tnom=26.826895261\n.dc|; s|^\.end\$|.control\nrun\nset wr_singlescale\nset wr_vecnames\noption numdgt=12\nwrdata ref.tmp.txt i(vm1) i(vm2)\n.endc\n.end|" knee.cir > ref.tmp.cir
ngspice -b ref.tmp.cir > /dev/null
{
    echo "# ngspice $(ngspice -v | sed -n 's/.*ngspice-\([0-9]*\).*/\1/p'), knee.cir, .temp = tnom = 26.826895261"
    echo "# rel_limit 1e-6 (LoHuWiKa#222 R2: every point within 1e-6 relative)"
    cat ref.tmp.txt
} > "$out"
rm -f ref.tmp.cir ref.tmp.txt
