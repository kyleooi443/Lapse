# Writes index.html for the Lapse film. Times are seconds on one shared timeline.
import re
BEAT=60/132
LATE=1.0; END=26.0
# Two quiet stops: six beats after the click, six beats after the file is gone.
FORGET=6*BEAT; NOTHING=6*BEAT
A=LATE; B=A+FORGET; Z=B+NOTHING # what each part of the film adds to its own times
names="menu.pdf meme-04.jpg final.pdf IMG_2041.jpg receipt.pdf slides.pptx archive.zip notes.txt final-v2.pdf photo-1.jpg resibo.pdf wallpaper.png form.docx screenshot-88.png map.pdf untitled.png budget.xlsx ticket.pdf basura.png logo-old.png final-final.pdf song.mp3 invoice.pdf meme-05.jpg scan.pdf untitled-2.png handout.pdf install.zip screenshot-89.png poster.png draft.docx IMG_2042.jpg final-REAL.pdf cat.gif copy.pdf".split()
assert len(names)==35
i=names.index('basura.png'); del names[i]
# Repeats get a number, the way a real Downloads folder does it.
C,R,seen,all_=23,15,{},[]
for n in range(C*R):
    if n==C*R//2: all_.append('basura.png'); continue
    x=names[(n*13+n//C*5)%len(names)]; seen[x]=seen.get(x,0)+1; a,b=x.rsplit('.',1)
    all_.append(x if seen[x]==1 else f'{a} ({seen[x]-1}).{b}')
names=all_
PIC='<svg viewBox="0 0 80 100"><path d="M4 0h50l22 22v78H4Z" fill="#f1f1f2" stroke="#c9c9cc" stroke-width="1.5"/><path d="M54 0v22h22Z" fill="#fff" stroke="#c9c9cc" stroke-width="1.5"/>%s</svg>'
IMG=PIC%'<rect x="21" y="38" width="38" height="29" rx="4" fill="none" stroke="#8b8b90" stroke-width="4"/><path d="m24 63 9-11 7 7 6-5 10 9Z" fill="#8b8b90"/><circle cx="49" cy="47" r="3" fill="#8b8b90"/>'
TXT=PIC%'<path d="M20 42h40M20 54h40M20 66h26" stroke="#8b8b90" stroke-width="4"/>'
tiles=''.join(f'<div class="tile" id="tile-{n}" style="left:{822+(n%C-11)*274}px;top:{465+(n//C-7)*250}px">{IMG if re.search("png|jpg|gif",x) else TXT}<b>{x}</b></div>' for n,x in enumerate(names))
logo=open('../logo/lockup.svg').read()
page,time_,word=re.findall(r'<path[^>]*/>',logo)
wd=lambda s:' '.join(f'<span class="w">{w}</span>' for w in s.split())
days=''.join(f'<b class="n" id="n{d}" data-layout-allow-overlap>{d}</b>' for d in range(7,0,-1))
sfx=[(f,t+late,v) for late,part in (
 (0,[('pop',.0,.5),('whoosh-short',2.1,.35),*[('key-press',2.2+k*.1,.28) for k in range(8)]]),
 (A,[('whoosh',3.28,.6),('pop',4.55,.6),('click',7.17,1),('whoosh-short',7.22,.4)]),
 (B,[*[('key-press',t-.07,.5) for t in (8.11,8.56,9.02,9.25,9.47,9.7)],('impact-bass-1',9.93,.35),('whoosh',10.75,.45)]),
 (Z,[('impact-bass-1',13.87,.55),('pop',14.8,.4),('click-soft',17.47,.7)])) for f,t,v in part]
dur={'pop':.72,'whoosh-short':.57,'whoosh':.57,'click':.36,'click-soft':.36,'key-press':.4,'impact-bass-1':2.1}
ends=[];au=''
for k,(f,t,v) in enumerate(sorted(sfx,key=lambda s:s[1])):
    lane=next((n for n,e in enumerate(ends) if e<=t),len(ends)); ends[lane:lane+1]=[t+dur[f]]
    au+=f'<audio id="s{k}" class="clip" src="assets/sfx/{f}.mp3" data-start="{t:.2f}" data-duration="{dur[f]}" data-volume="{v}" data-track-index="{10+lane}"></audio>\n'
def clip(id,a,b,html,n):
    a=round(a,3); b=round(min(END,b),3)
    return f'<section id="{id}" class="clip" data-start="{a}" data-duration="{round(b-a,3)}" data-track-index="{n}">{html}</section>\n'
body=(clip('ground',0,END,'<canvas id="chars" width="1920" height="1080" data-layout-ignore></canvas>',0)
+clip('wall',0,A+3.75,f'<div id="cam">{tiles}</div><h2 id="t1">{wd("You download it.")}</h2><h2 id="t2">{wd("You need it once.")}</h2><h2 id="t3">{wd("It just stays there.")}</h2>',1)
+clip('ask',A+3.7,A+7.75,f'''<h2 id="t4">{wd("Decide now.")}</h2><div id="zoom"><div id="popup">{IMG}<b>Keep “basura.png” for how long?</b><p>It moves to Trash after that.</p>
<i style="left:54px;width:166px">1 day</i><i id="pick" style="left:244px;width:190px">7 days</i><i id="other" style="left:458px;width:217px">30 days</i><i style="left:699px;width:301px">Never expire</i><em>Not now</em></div></div>''',2)
+clip('count',A+7.2,B+11.25,f'<div id="flood"><canvas id="level" width="1920" height="1080"></canvas><div id="roll">{days}</div><h2 id="left">days left</h2><h2 id="left1">day left</h2><h2 id="up">Lapse remembers.</h2></div>',3)
+clip('pointer',A+5.7,A+7.6,'<div id="follow"><svg id="cursor" viewBox="0 0 24 34"><path d="M2 2v24l6-5.5 4 9.500 4.500-2-4-9.200H21Z" fill="#000" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg></div>',4)
+clip('forget',A+7.6,B+7.3,f'<h2 id="t8">{wd("Now forget it.")}</h2>',4)
+clip('trash',B+11.0,B+13.95,'<h2 id="t5"><span class="w">Off</span> <span class="w">to</span> <span class="w">the</span></h2><div id="bins"><h2 id="b1">Trash.</h2><h2 id="b2">Recycle Bin.</h2></div><p id="m1">On a Mac</p><p id="m2">On Windows</p>',5)
+clip('nothing',B+13.95,Z+13.9,f'<h2 id="t9">{wd("You never thought")}</h2><h2 id="t10">{wd("about it again.")}</h2>',5)
+clip('claim',Z+13.9,Z+16.95,f'<h2 id="t6">Decide now.</h2><h2 id="t7">{wd("Forget it later.")}</h2>',6)
+clip('end',Z+16.95,END,f'<svg id="logo" viewBox="0 0 154 48"><g transform="translate(-5 0)"><g id="lp">{page}</g><g id="lt">{time_}</g></g><g id="lw">{word}</g></svg>',7))
html=open('film.tpl').read().replace('@@BODY',body+au).replace('@@END',str(END)).replace('@@LATE',str(LATE)).replace('@@FORGET',str(FORGET)).replace('@@NOTHING',str(NOTHING))
open('index.html','w').write(html)
