from ctypes import *
from sys import argv
lib=CDLL(argv[1])
def api(name,out,*inp):
 f=getattr(lib, 'csound'+name); f.restype=out; f.argtypes=inp; return f
p=c_void_p
cs=api('Create',p,p,c_char_p)(None,None)
api('SetOption',c_int,p,c_char_p)(cs,b'-n -d -m0')
orc=b"""
sr=48000
ksmps=64
nchnls=2
0dbfs=1
instr 1
aTone init 0.01
outc aTone,aTone
endin
"""
co=api('CompileOrc',c_int,p,c_char_p,c_int)
assert co(cs,orc,0)==0
api('EventString',None,p,c_char_p,c_int)(cs,b'i1 0 -1\nf0 z',0)
assert api('Start',c_int,p)(cs)==0
perform=api('PerformKsmps',c_int,p)
assert perform(cs)==0
cold=b"""
gkGain init 1.5
opcode ColdEcho, aa, aa
  aL, aR xin
  aDelay delay aL, 0.004
  xout aL * gkGain + aDelay * 0.5, aR * -2
endop
"""
assert co(cs,cold,0)==0
factory=api('UgenFactoryNew',p,p)(cs)
assert factory
ugen=api('UgenNew',p,p,c_char_p,c_char_p,c_char_p)(factory,b'ColdEcho',b'aa',b'aa')
print('UGen',hex(ugen) if ugen else None, flush=True)
assert ugen
context=api('UgenContextNew',p,p)(factory)
assert context and api('UgenSetContext',c_bool,p,p)(ugen,context)
var=api('UgenVarGetData',POINTER(c_double),p)
input_v=[var(api('UgenGetInVar',p,p,c_int)(ugen,i)) for i in range(2)]
output_v=[var(api('UgenGetOutVar',p,p,c_int)(ugen,i)) for i in range(2)]
ini=api('UgenInit',c_int,p)
print('init:',ini(ugen), flush=True)
for n in range(64):
 input_v[0][n]=0.125
 input_v[1][n]=0.25
ugperform=api('UgenPerform',c_int,p)
for n in range(4):
 print('perform',n,ugperform(ugen),output_v[0][0],output_v[1][0],flush=True)
api('UgenDelete',c_bool,p)(ugen)
api('UgenContextDelete',c_bool,p)(context)
api('UgenFactoryDelete',c_bool,p)(factory)
api('Destroy',None,p)(cs)
