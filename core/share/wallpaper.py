# Rendered with Blender; afterwards each picture got one 3x3 blur (1 2 1), which takes the beads off its bright one-pixel edges.
import bpy, numpy as np, sys, math
out, mode, W, S = sys.argv[sys.argv.index("--")+1:]; W=int(W); S=int(S)
bpy.ops.wm.read_factory_settings(use_empty=True); sc=bpy.context.scene
# name: seed, the sheet's five colours, the sky, three lamps
MORE={"dune":(34,["1a1210","5a2f22","b8683c","e8b27a","f7e6cc"],"2a1a14",["ffd2a0","ff8a5a","7a90c0"]),
      "aurora":(58,["03141a","06403f","0f9a72","7be08a","e8f7b0"],"041c24",["8affc0","20c8a0","4a6aff"]),
      "ink":(73,["08090d","1b1e29","3a4056","7d86a3","dfe4f2"],"0c0e16",["c8d2ff","8a94c0","5a6290"]),
      "ember":(96,["14060a","4a0d1c","b3202c","ff6a3a","ffd08a"],"1c080c",["ff8a4a","ff3a4a","8a3aff"])}
more=MORE.get(mode)
rng=np.random.default_rng(more[0] if more else 7 if mode=="me" else 21)
# a sheet folded by warped waves
n,m=2400,2400; x=np.linspace(-9,9,n); y=np.linspace(-4,16,m); X,Y=np.meshgrid(x,y)
def waves(X,Y,k,f0,amp,ang,spread):
    h=0
    for i in range(k):
        a=ang+rng.normal()*spread; f=f0*(1.45**i); p=rng.uniform(0,6.28)
        h=h+amp*(0.52**i)*np.sin((X*np.cos(a)+Y*np.sin(a))*f+p)
    return h
wx=waves(X,Y,3,.28,1.5,1.2,.7); wy=waves(X,Y,3,.25,1.3,.3,.7)
U,V=X+wx,Y+wy
h=waves(U,V,3,.55 if mode=="me" else .8,1.0 if mode=="me" else .8,.55 if mode=="me" else 1.0,.35)
r=1-np.abs(np.sin(U*(.42 if mode=="me" else .62)+V*(.33 if mode=="me" else .3)+waves(X,Y,2,.35,.8,1,.5)))   # soft creases
Z=h*.62+(r**2.2)*1.15
co=np.stack([X,Y,Z],-1).reshape(-1,3)
me=bpy.data.meshes.new("s"); idx=np.arange(n*m).reshape(m,n)
f=np.stack([idx[:-1,:-1],idx[:-1,1:],idx[1:,1:],idx[1:,:-1]],-1).reshape(-1,4)
me.vertices.add(len(co)); me.vertices.foreach_set("co",co.astype(np.float32).ravel())
me.loops.add(f.size); me.loops.foreach_set("vertex_index",f.astype(np.int32).ravel())
me.polygons.add(len(f)); me.polygons.foreach_set("loop_start",np.arange(0,f.size,4,dtype=np.int32))
me.update(); me.validate(); me.polygons.foreach_set("use_smooth",np.ones(len(f),bool))
o=bpy.data.objects.new("s",me); sc.collection.objects.link(o)
mat=bpy.data.materials.new("m"); mat.use_nodes=True; nt=mat.node_tree; b=next(x for x in nt.nodes if x.type=="BSDF_PRINCIPLED")
lin=lambda c:tuple((v/12.92 if v<=.04045 else ((v+.055)/1.055)**2.4) for v in (int(c[i:i+2],16)/255 for i in (0,2,4)))+(1,)
geo=nt.nodes.new("ShaderNodeNewGeometry"); sep=nt.nodes.new("ShaderNodeSeparateXYZ"); nt.links.new(geo.outputs["Position"],sep.inputs[0])
mix=nt.nodes.new("ShaderNodeMath"); mix.operation="MULTIPLY_ADD"; mix.inputs[1].default_value=.055; mix.inputs[2].default_value=.38; nt.links.new(sep.outputs["X"],mix.inputs[0])
ad=nt.nodes.new("ShaderNodeMath"); ad.operation="MULTIPLY_ADD"; ad.inputs[1].default_value=.16; nt.links.new(sep.outputs["Z"],ad.inputs[0]); nt.links.new(mix.outputs[0],ad.inputs[2])
ramp=nt.nodes.new("ShaderNodeValToRGB"); nt.links.new(ad.outputs[0],ramp.inputs[0])
cols=more[1] if more else (["150b45","4a1a9c","c22a8a","ff6a5a","ffc078"] if mode=="me" else ["020a2e","0a2fa8","0793c4","7a2ce0","ff3d9a"])
el=ramp.color_ramp.elements
for i,c in enumerate(cols):
    e=el[i] if i<2 else el.new(0); e.position=i/(len(cols)-1); e.color=lin(c)
# re-set positions, elements sort themselves
for i,(e,c) in enumerate(zip(el,cols)): e.position=i/(len(cols)-1); e.color=lin(c)
nt.links.new(ramp.outputs[0],b.inputs["Base Color"])
for k,v in {"Roughness":.34,"Sheen Weight":.5,"Sheen Roughness":.35,"Coat Weight":.35,"Coat Roughness":.18,"Subsurface Weight":0,"Metallic":.35}.items():
    if k in b.inputs: b.inputs[k].default_value=v
me.materials.append(mat)
w=bpy.data.worlds.new("w"); sc.world=w; w.use_nodes=True; bg=next(x for x in w.node_tree.nodes if x.type=="BACKGROUND"); bg.inputs[0].default_value=lin(more[2] if more else "1a1050" if mode=="me" else "03103a"); bg.inputs[1].default_value=.55
def area(loc,rot,size,power,c):
    l=bpy.data.lights.new("l","AREA"); l.size=size; l.energy=power; l.color=lin(c)[:3]; a=bpy.data.objects.new("l",l); a.location=loc; a.rotation_euler=[math.radians(v) for v in rot]; sc.collection.objects.link(a)
if more:
    area((-8,14,6),(-68,0,-25),6,2300,more[3][0]); area((9,6,7),(-20,50,0),5,900,more[3][1]); area((-7,-3,6),(35,-40,0),5,700,more[3][2])
elif mode=="me":
    area((-8,14,6),(-68,0,-25),6,2600,"ff9a62"); area((9,6,7),(-20,50,0),5,900,"ff4fa0"); area((-7,-3,6),(35,-40,0),5,700,"5a6bff")
else:
    area((8,13,6),(-68,0,28),9,1500,"ff4fb0"); area((-9,6,7),(-15,-50,0),9,900,"18c8ff"); area((5,-3,6),(35,38,0),8,500,"6a5bff")
c=bpy.data.cameras.new("c"); cam=bpy.data.objects.new("c",c); sc.collection.objects.link(cam); sc.camera=cam
cam.location=(0,-5.2,5.6); cam.rotation_euler=(math.radians(58),0,0); c.lens=32
c.dof.use_dof=True; c.dof.focus_distance=8.5; c.dof.aperture_fstop=.9
sc.render.engine="CYCLES"; sc.cycles.samples=S; sc.cycles.use_denoising=True
try:
    p=bpy.context.preferences.addons["cycles"].preferences; p.compute_device_type="METAL"; p.get_devices()
    for d in p.devices: d.use=True
    sc.cycles.device="GPU"
except Exception as e: print("cpu",e)
sc.render.resolution_x=W; sc.render.resolution_y=W*9//16; sc.view_settings.view_transform="AgX"
try: sc.view_settings.look="AgX - Medium High Contrast"
except Exception: pass
sc.render.filepath=out; bpy.ops.render.render(write_still=True)
