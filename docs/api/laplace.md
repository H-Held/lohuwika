# Transfer functions (`laplace=`)

Describe a filter, controller, sensor or motor directly as transfer function H(s). Ticket: LoHuWiKa#078.

```spice
low-pass of second order, 1 kHz, damping 0.3
V1 in 0 pulse(0 1 0 1n 1n 1 2)
.param w0=6283 z=0.3
E1 out 0 in 0 laplace=w0^2/(s^2+2*z*w0*s+w0^2)
.tran 1u 4m
.end
```

```text
E<name> <out+> <out-> <in+> <in-> laplace=<H(s)>     voltage: v(out) = H(s) * v(in)
G<name> <out+> <out-> <in+> <in-> laplace=<H(s)>     current from out+ through the source to out-
```

- Same form as LTspice; `{...}` around H(s) is allowed. Not accepted: the form without input nets
  (`E1 out 0 laplace=...`) and the LTspice options `window`, `nfft` and `mtol`.
- `<H(s)>`: numbers, parameters of `.param`, `s`, `+ - * / ^`, parentheses, functions of numbers
  (`sqrt(2)`). Powers of terms with `s` are whole numbers. `s` is always the variable, also when a
  parameter has this name.
- **Delay:** one factor `exp(-s*<T>)`, for example `exp(-s*1m)/(1+s*1m)`. Before t = 0 the input is taken as
  constant.

## How it runs

- H(s) becomes one numerator and one denominator with real coefficients, and these become state equations
  in controllable canonical form with s scaled by w0 = |a0/aN|^(1/N). Common factors are not cancelled.
- Every state is a node `<name>#1`, `<name>#2`, ... with a capacitor. So the states follow the integration method and the
  error control of the run, and they are columns of the CSV. Hide them with `--save`.
- A delay adds the node `<name>#delay`. Such a circuit runs on the general solver, not on the
  compiled one (`--timing` names the reason `delayed source`).
- Operating point and DC sweep: H(0), without delay.
- **Pole at 0** (integrator): H(0) is infinite. With a DC input other than 0 the operating point is a huge
  number without a meaning. Use `uic` in `.tran`, or close the loop.

## Limits and errors

| Code | Text | When |
|---|---|---|
| E1120 | `<element>: laplace expression is not a rational function of s: '<term>'` | `sqrt(s)`, `s^1.5`, `v(a)`, `time`, `exp` other than one delay factor, a delay in a sum or a denominator |
| E1121 | `<element>: laplace numerator degree <n> above denominator degree <d>` | `s`, `s^2/(1+s)`: add a pole far above the frequencies you need |
| E1122 | `<element>: laplace denominator is zero` | |
| E1123 | `<element>: laplace order <n>, limit 20` | split it into several sources |
| E1124 | `<element>: laplace coefficients out of the number range` | a coefficient is beyond 1e308 or below 1e-308 |

- `warning: <element>: unstable pole at <p> rad/s`: a pole has a real part above 0, so the output grows
  without end. The run continues. A complex pole is shown as `<real> +- <imaginary>j`.
- Fewer than four nets: `<element>: laplace needs four nets: <out+> <out-> <in+> <in-> laplace=<expr>`.
- [`.ac`](ac-analysis.md): the exact value H(j 2 pi f), also of the delay.

Import from LTspice schematics: [import-asc.md](import-asc.md). H(s) from measured data:
[fit-rational.md](fit-rational.md).
