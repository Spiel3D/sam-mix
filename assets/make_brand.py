# Identité Sam Mix : six niveaux de son superposés dessinent le « S ». Le dessin est identique une fois retourné.
import cairocffi as c, io, math, os
from PIL import Image, ImageDraw, ImageFont
SLATE=(0x2A,0x2F,0x38); WELL=(0x15,0x18,0x1D); INK=(0xF3,0xEF,0xE4)
TOP,END='#FFD08A','#EE6A45'
BARS=((31,82),(18,43),(18,72),(28,82),(57,82),(18,69)); TINY=((30,84),(16,42),(16,84),(58,84),(16,70))
h=lambda t:'#%02X%02X%02X'%t
rgb=lambda t:[int(t[i:i+2],16)/255 for i in (1,3,5)]
def tint(t): return [(1-t)*u+t*v for u,v in zip(rgb(TOP),rgb(END))]
# (barres, épaisseur, premier centre, pas) : cinq barres plus grasses sous 25 pixels
def geo(n): return (TINY,13.5,17,16.5) if n<=24 else (BARS,8.8,17.5,13)
def mark(x,n):
    l,w,y,d=geo(n); x.set_line_width(w); x.set_line_cap(1)
    for i,(a,b) in enumerate(l): x.set_source_rgb(*tint(i/(len(l)-1))); x.move_to(a+w/2,y+i*d); x.line_to(b-w/2,y+i*d); x.stroke()
def svg():
    l,w,y,d=geo(256)
    return ''.join(f'<rect x="{a}" y="{y+i*d-w/2:g}" width="{b-a}" height="{w}" rx="{w/2}" fill="{h(tuple(round(v*255) for v in tint(i/(len(l)-1))))}"/>' for i,(a,b) in enumerate(l))
def surf(n): s=c.ImageSurface(c.FORMAT_ARGB32,n*4,n*4); x=c.Context(s); x.scale(n*4/100,n*4/100); return s,x
def pil(s,n): b=io.BytesIO(); s.write_to_png(b); b.seek(0); return Image.open(b).convert('RGBA').resize((n,n),Image.LANCZOS)
def tile(n,r=22,bg=None):
    if n==16: return tiny()
    s,x=surf(n); x.new_sub_path(); x.arc(100-r,r,r,-math.pi/2,0); x.arc(100-r,100-r,r,0,math.pi/2); x.arc(r,100-r,r,math.pi/2,math.pi); x.arc(r,r,r,math.pi,1.5*math.pi); x.close_path()
    if bg: x.set_source_rgb(*[v/255 for v in bg])
    else: g=c.LinearGradient(0,0,30,100); g.add_color_stop_rgb(0,*rgb('#353D4A')); g.add_color_stop_rgb(1,*rgb('#171A20')); x.set_source(g)
    x.fill(); mark(x,n); return pil(s,n)
def tiny():
    # 16 pixels : chaque barre tombe pile sur les pixels
    s,x=surf(16); x.new_sub_path(); [x.arc(cx,cy,20,a,a+math.pi/2) for cx,cy,a in ((80,20,-math.pi/2),(80,80,0),(20,80,math.pi/2),(20,20,math.pi))]; x.close_path(); x.set_source_rgb(*rgb('#20252D')); x.fill()
    im=pil(s,16); d=ImageDraw.Draw(im)
    for i,(a,b) in enumerate(((4,12),(3,6),(3,12),(9,12),(3,11))): d.rectangle((a,1+i*3,b,2+i*3),fill=tuple(round(v*255) for v in tint(i/4))+(255,))
    return im
def bare(n,ink=None): s,x=surf(n); mark(x,n); return pil(s,n)
if __name__=='__main__':
    im={n:tile(n) for n in (16,20,24,32,40,48,64,256)}
    im[256].save('assets/icon.ico',sizes=[(n,n) for n in im],append_images=[im[n] for n in im if n!=256])
    open('assets/icon-64.rgba','wb').write(im[64].tobytes())
    os.makedirs('assets/logo',exist_ok=True)
    tile(1024).save('assets/logo/Sam Mix icone.png'); bare(1024).save('assets/logo/Sam Mix symbole.png')
    g=svg()
    grad='<defs><linearGradient id="g" x1="0" y1="0" x2=".3" y2="1"><stop stop-color="#353D4A"/><stop offset="1" stop-color="#171A20"/></linearGradient></defs>'
    open('assets/logo/Sam Mix icone.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">{grad}<rect width="100" height="100" rx="22" fill="url(#g)"/>{g}</svg>')
    open('assets/logo/Sam Mix symbole.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">{g}</svg>')
    open('ui/logo.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="16 11 68 78">{g}</svg>')
    # mot-symbole
    from fontTools.ttLib import TTFont
    from fontTools.varLib.instancer import instantiateVariableFont
    f=TTFont('ui/fonts/font.woff2'); f=instantiateVariableFont(f,{'wght':750}); f.flavor=None; f.save('/tmp/sofia.ttf')
    def word(size,ink,bg=None):
        ft=ImageFont.truetype('/tmp/sofia.ttf',int(size*.78)); d=ImageDraw.Draw(Image.new('RGBA',(9,9))); b=d.textbbox((0,0),'Sam Mix',font=ft)
        W=int(size*1.02+b[2]-b[0]+size*.08); im=Image.new('RGBA',(W,size),(*bg,255) if bg else (0,0,0,0)); im.alpha_composite(bare(size,ink),(0,0)); ImageDraw.Draw(im).text((int(size*.98)-b[0],(size-(b[3]-b[1]))//2-b[1]),'Sam Mix',font=ft,fill=(*ink,255)); return im
    word(512,INK).save('assets/logo/Sam Mix logo clair.png'); word(512,SLATE).save('assets/logo/Sam Mix logo sombre.png')
    # planche d'aperçu
    P=Image.new('RGB',(1600,900),SLATE); ImageDraw.Draw(P).rectangle((800,0,1600,450),fill=INK)
    a=word(190,INK); P.paste(a,((800-a.width)//2,130),a); a=word(190,SLATE); P.paste(a,(800+(800-a.width)//2,130),a)
    ImageDraw.Draw(P).rectangle((0,450,1600,900),fill=WELL); x=110
    for n in (256,128,64,48,32,16): t=tile(n); P.paste(t,(x,675-n//2),t); x+=n+56
    a=bare(230); P.paste(a,(1260,560),a); P.save('assets/logo/Sam Mix planche.png')
    # installateur : bandeau et page latérale
    B=Image.new('RGB',(150,57),(255,255,255)); a=word(44,SLATE); B.paste(a.resize((int(a.width*.72),32)),(6,12),a.resize((int(a.width*.72),32))); B.save('installer/bandeau.bmp')
    L=Image.new('RGB',(164,314),SLATE); a=bare(156); L.paste(a,(4,52),a); a=ImageFont.truetype('/tmp/sofia.ttf',30); d=ImageDraw.Draw(L); w=d.textlength('Sam Mix',font=a); d.text(((164-w)/2,212),'Sam Mix',font=a,fill=INK); L.save('installer/cote.bmp')
