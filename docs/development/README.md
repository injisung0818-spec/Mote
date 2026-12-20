# Local checks

Use Git and Python 3.10 or newer. From a fresh checkout on macOS run

```sh
git clone https://github.com/injisung0818-spec/Mote.git
cd Mote
python3 -m venv .venv
source .venv/bin/activate
python -m pip install PyYAML==6.0.3
python scripts/check.py
```

On Windows use `py -3 -m venv .venv` and run both Python commands with
`.venv\Scripts\python.exe` instead of `python`. No activation is required.

Stage new files before checking so Git lists them. Run `git diff --cached --check`
and review `git diff --cached` before committing. Keep local overrides in ignored
`*.local.*` files. See the [test plan](../testing/README.md) for future native checks.
