# capture-proof

Roadmap step 1. A small app that proved the capture plan; the results are in
[architecture.md](../../docs/architecture.md#proven-by-experiment). It is not part of Boncuk.

```bash
./build.sh
open -n "target/Boncuk Proof.app" --args permissions
./run.sh filtered 9 --tone --camera
./run.sh control 7 --unfiltered
./run.sh killed 9 --kill
```

It records your real screen and room. Files stay in `target/recordings`, outside git.
