import sys
W='assets/shaders/sprite.wgsl';S='crates/sf_render/src/sprite.rs'
M={
'none':[],
'fills':[],
'multiply-instead-of-add':(W,'(has - had) / (1.0 + had)','own'),
'add-without-the-lights-before':(W,'i < in.which','i < 0u'),
'no-cap':(W,'sum * min(1.0, fx.eye.w / max(top, 1e-6))','sum'),
'old-fill-px':(S,'(w - r).max(NEAREST), w + r','w.max(NEAREST), w.max(NEAREST)'),
'no-check-of-sprites':(S,'if sane(s) && ','if '),
'no-check-of-lights':(S,'''sane(&self.pos_radius)
            && sane(&self.light)
            && ''',''),
'order-as-given':(S,'    out.sort_by(|a, b| b.strength().total_cmp(&a.strength()));\n',''),
'hard-budget-edge':(S,'(left / cost).clamp(0.0, 1.0)','if left >= cost { 1.0 } else { 0.0 }'),
'falloff-without-the-6':(W,'(1.0 + 6.0 * far)','1.0'),
'falloff-squared-once':(W,'(near * near / ','(near / '),
'flash-ignored':(W,'fx.forward.w * (near','(near'),
'no-lit-side':(W,'const SIDE_LIGHT: f32 = 0.7','const SIDE_LIGHT: f32 = 0.0'),
'lit-side-reversed':(W,'const SIDE_LIGHT: f32 = 0.7','const SIDE_LIGHT: f32 = -0.7'),
'glow-place-by-plain-light':(S,'let v = v * v;',''),
'no-glow':(S,'if light.max_element() <= 0.0 {','if light.max_element() <= 1e9 {'),
'smoke-glows':(S,'if e.lit { 0 } else { e.frames }','e.frames'),
'no-haze-on-sprites':(W,'if (haze.sun_tint.w > 0.5)','if (haze.sun_tint.w > 9.5)'),
}
if __name__=='__main__':
    m=M[sys.argv[1]]
    if m:
        s=open(m[0],newline='').read().replace('\r\n','\n'); assert s.count(m[1])==1,s.count(m[1])
        open(m[0],'w',newline='\n').write(s.replace(m[1],m[2]))
