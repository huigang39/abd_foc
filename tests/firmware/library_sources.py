#!/usr/bin/env python3
"""Use the firmware manifest for native test source selection too."""
import json
from pathlib import Path
import sys

files = json.loads(Path('codebase/library.json').read_text())['files']
if sys.argv[1] == 'includes':
    for directory in sorted({str(Path(f['path']).parent) for f in files}):
        print('-Icodebase/' + directory)
else:
    speed = sys.argv[2] == '1'
    for file in files:
        if file['path'].endswith('.c') and (file.get('feature', '') in (('', 'speed') if speed else ('',)) or file['path'] == 'application/communication/host.c') and file.get('vendor', '') in ('', 'svpwm'):
            print('codebase/' + file['path'])
