#!/usr/bin/env python3
"""Count tracker status from 06-PROGRESS-TRACKER.md and check every PRD ID has a row."""
import re,sys,collections,pathlib
d=pathlib.Path(__file__).resolve().parent.parent
prd=(d/'02-PRD.md').read_text(); trk=(d/'06-PROGRESS-TRACKER.md').read_text()
ids=set(re.findall(r'^- ((?:NFR|FR)-[A-Z0-9]+-\d+)',prd,re.M))
rows=[l.split('|')[1:-1] for l in trk.splitlines() if re.match(r'\| (?:NFR|FR)-',l)]
have={r[0].strip() for r in rows}
miss=sorted(ids-have); extra=sorted(have-ids)
fr=[r for r in rows if r[0].strip().startswith('FR-')]
c=collections.Counter(r[5].strip() for r in fr); t=collections.Counter(r[6].strip() for r in fr)
print('FR rows',len(fr),'| Build',dict(c),'| Test',dict(t))
print('PRD IDs',len(ids),'missing in tracker',miss,'unknown in tracker',extra)
sys.exit(1 if miss or extra else 0)
