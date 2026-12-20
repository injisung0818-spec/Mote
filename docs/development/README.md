# 로컬 개발 환경과 검사

Git과 Python 3.10 이상을 준비합니다. macOS에서는 다음 명령으로 저장소를 복제하고 검사를 실행합니다.

```sh
git clone https://github.com/injisung0818-spec/Mote.git
cd Mote
python3 -m venv .venv
source .venv/bin/activate
python -m pip install PyYAML==6.0.3
python scripts/check.py
```

Windows에서는 저장소 복제 후 해당 디렉터리에서 `py -3 -m venv .venv`로 가상 환경을 만듭니다.
마지막 두 명령의 `python`을 `.venv\Scripts\python.exe`로 바꾸면 가상 환경을 따로 활성화할 필요가 없습니다.

새 파일은 Git이 검사 대상으로 인식하도록 먼저 스테이징합니다. 커밋 전에 `git diff --cached --check`를 실행하고
`git diff --cached`로 변경 내용을 검토합니다. 로컬 설정은 Git이 무시하는 `*.local.*` 파일에 저장합니다.
향후 플랫폼별 검사는 [테스트 계획](../testing/README.md)을 참고하세요.
