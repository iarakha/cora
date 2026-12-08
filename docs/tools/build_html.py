#!/usr/bin/env python3
"""Render docs/*.md to docs/html/*.html (dark Lethe theme) with a sidebar index. Needs markdown-it-py."""
import pathlib,re,html
from markdown_it import MarkdownIt
d=pathlib.Path(__file__).resolve().parent.parent; out=d/'html'; out.mkdir(exist_ok=True)
md=MarkdownIt('commonmark',{'html':False}).enable('table')
files=sorted(p for p in d.glob('*.md') if p.name!='README.md')
titles={p.name:(re.search(r'^# (.+)$',p.read_text(),re.M) or [None,p.stem])[1] for p in files}
CSS="""
:root{--bg:#0E0E10;--side:#141416;--surf:#1A1A1D;--elev:#222226;--b:#242428;--b2:#34343A;--t1:#F4F4F5;--t2:#A1A1AA;--t3:#6C6C75}
*{box-sizing:border-box}html{scroll-behavior:smooth}
body{margin:0;background:var(--bg);color:var(--t1);font:14px/1.6 -apple-system,'SF Pro Text',system-ui,sans-serif;display:flex}
nav{position:fixed;inset:0 auto 0 0;width:260px;background:var(--side);border-right:1px solid var(--b);padding:20px 12px;overflow:auto}
nav .brand{font-weight:600;letter-spacing:.14em;font-size:13px;padding:4px 10px 16px}
nav a{display:block;color:var(--t2);text-decoration:none;padding:7px 10px;border-radius:8px;font-size:13px}
nav a:hover{background:#1E1E21;color:var(--t1)}nav a.on{background:#2A2A2F;color:var(--t1);font-weight:500}
nav .toc{margin:6px 0 14px 8px;border-left:1px solid var(--b);padding-left:6px}
nav .toc a{font-size:12px;padding:4px 8px;color:var(--t3)}nav .toc a:hover{color:var(--t1)}
main{margin-left:260px;max-width:1080px;padding:48px 56px 120px;width:100%}
h1{font-size:28px;letter-spacing:-.02em;margin:0 0 8px}h2{font-size:20px;margin:48px 0 12px;padding-top:20px;border-top:1px solid var(--b);letter-spacing:-.01em}
h3{font-size:15px;margin:28px 0 8px}p,li{color:#D4D4D8}a{color:var(--t1)}hr{border:0;border-top:1px solid var(--b);margin:28px 0}
code{background:var(--elev);padding:1px 6px;border-radius:5px;font:12px ui-monospace,'SF Mono',monospace;color:var(--t1)}
pre{background:var(--surf);border:1px solid var(--b);border-radius:12px;padding:14px;overflow:auto}pre code{background:none;padding:0}
.tw{overflow:auto;border:1px solid var(--b);border-radius:12px;margin:14px 0;background:var(--surf)}
table{border-collapse:collapse;width:100%;font-size:13px}th{position:sticky;top:0;background:var(--elev);text-align:left;font-weight:600;color:var(--t1)}
th,td{padding:8px 12px;border-bottom:1px solid var(--b);vertical-align:top}tr:last-child td{border-bottom:0}tr:hover td{background:#1E1E21}
td:first-child{white-space:nowrap}strong{color:var(--t1)}blockquote{margin:12px 0;padding:4px 14px;border-left:3px solid var(--b2);color:var(--t2)}
@media(max-width:900px){nav{display:none}main{margin:0;padding:24px}}
"""
def slug(s): return re.sub(r'[^a-z0-9]+','-',re.sub(r'<.*?>','',s).lower()).strip('-')
for p in files:
    src=p.read_text(); toks=md.parse(src); heads=[]
    for i,t in enumerate(toks):
        if t.type=='heading_open' and t.tag in('h2',):
            txt=toks[i+1].content; t.attrSet('id',slug(txt)); heads.append((slug(txt),txt))
    body=md.renderer.render(toks,md.options,{})
    body=re.sub(r'<table>',r'<div class="tw"><table>',body); body=body.replace('</table>','</table></div>')
    body=re.sub(r'href="(\d\d-[^"#]+)\.md',r'href="\1.html',body)
    nav=''.join(f'<a class="{"on" if q==p else ""}" href="{q.stem}.html">{html.escape(titles[q.name].split(" — ")[-1] if " — " in titles[q.name] else titles[q.name])}<br><span style="color:var(--t3);font-size:11px">{q.name}</span></a>'+(('<div class="toc">'+''.join(f'<a href="#{i}">{html.escape(t)}</a>' for i,t in heads)+'</div>') if q==p else '') for q in files)
    (out/f'{p.stem}.html').write_text(f'<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>{html.escape(titles[p.name])}</title><style>{CSS}</style><nav><div class=brand>LETHE DOCS</div>{nav}</nav><main>{body}</main>')
(out/'index.html').write_text(f'<meta http-equiv=refresh content="0;url={files[0].stem}.html">')
print('built',len(files),'pages ->',out)
