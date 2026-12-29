# Icônes du plugin Stream Deck.
import cairocffi as c, math
D='deck/fr.novamix.deck.sdPlugin/img/'
W=(1,1,1); INK=(.93,.94,.96); BG=(.165,.184,.22)
def spk(x,on):
    x.move_to(18,30); x.line_to(26,30); x.line_to(37,20); x.line_to(37,52); x.line_to(26,42); x.line_to(18,42); x.close_path(); x.fill()
    x.set_line_width(3.6); x.set_line_cap(1)
    for r in (9,16): x.new_sub_path(); x.arc(39,36,r,-.8,.8); x.stroke()
def stop(x,on): x.rectangle(23,23,26,26); x.fill()
def mic(x,on):
    x.set_line_cap(1); x.set_line_width(13); x.move_to(36,22); x.line_to(36,33); x.stroke()
    x.set_line_width(3.6); x.new_sub_path(); x.arc(36,33,12.5,0,math.pi); x.stroke(); x.move_to(36,46); x.line_to(36,53); x.stroke()
    if on: x.set_line_width(5); x.move_to(18,18); x.line_to(54,54); x.stroke()
def load(x,on):
    x.set_line_width(3.8); x.set_line_cap(1); x.set_line_join(1); x.move_to(18,42); x.line_to(18,52); x.line_to(54,52); x.line_to(54,42); x.stroke(); x.move_to(36,18); x.line_to(36,42); x.move_to(27,33); x.line_to(36,42); x.line_to(45,33); x.stroke()
def rec(x,on): x.arc(36,36,15,0,7); x.fill()
def volume(x,on):
    x.set_line_cap(1); x.set_line_width(4.5); x.move_to(26,16); x.line_to(26,56); x.stroke(); x.rectangle(17,27,18,9); x.fill()
    x.move_to(48,24); x.line_to(48,38); x.move_to(41,31); x.line_to(55,31); x.stroke(); x.move_to(41,49); x.line_to(55,49); x.stroke()
def voice(x,on):
    x.set_line_cap(1); x.set_line_width(5)
    for i,h in enumerate((8,20,34,14,28,10)): X=16+i*8; x.move_to(X,36-h/2); x.line_to(X,36+h/2); x.stroke()
def out(name,n,f,on,bg,ink,y=0):
    for k,s in ((1,''),(2,'@2x')):
        S=c.ImageSurface(c.FORMAT_ARGB32,n*k,n*k); x=c.Context(S); x.scale(n*k/72,n*k/72)
        if bg: x.set_source_rgb(*bg); x.paint()
        x.translate(0,y); x.set_source_rgb(*ink); f(x,on); S.write_to_png(D+name+s+'.png')
R=(.9,.33,.29); O=(.94,.5,.35)
for n,f in (('sound',spk),('stop',stop),('mute',mic),('voice',voice),('volume',volume),('load',load),('rec',rec)): out('a-'+n,20,f,False,None,W)
out('sound',72,spk,0,BG,INK,-9); out('sound-on',72,spk,1,O,(.1,.12,.14),-9); out('volume',72,volume,0,BG,INK,-11); out('voice',72,voice,0,BG,INK,-9); out('voice-on',72,voice,1,(.65,.59,.9),(.1,.12,.14),-9); out('stop',72,stop,0,BG,INK,-9); out('mic',72,mic,0,BG,INK,-9); out('mic-off',72,mic,1,R,W,-9); out('load',72,load,0,BG,INK,-9); out('rec',72,rec,0,BG,R,-9); out('rec-on',72,rec,1,R,W,-9)
out('cat',28,spk,0,None,W)
from PIL import Image
import sys; sys.path.insert(0,'assets'); from make_brand import tile
tile(256).save(D+'plugin.png'); tile(512).save(D+'plugin@2x.png')
