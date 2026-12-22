// Convert the Rust-generated RT_ICON resources to the equivalent NSIS .ico.
import fs from 'node:fs';
const file=fs.readFileSync(process.argv[2]);
const images=[];
for(let i=0;i<file.length;){
  const len=file.readUInt32LE(i);
  const start=i+file.readUInt32LE(i+4);
  if(file.readUInt16LE(i+10)===3)images.push(file.subarray(start,start+len));
  i=(start+len+3)&~3;
}
if(!images.length) throw Error('Missing RT_ICON');
const head=Buffer.alloc(6+16*images.length);
head.writeUInt16LE(1,2);head.writeUInt16LE(images.length,4);
let offset=head.length;
images.forEach((b,i)=>{
  const p=6+i*16;
  head[p]=head[p+1]=b.readUInt32LE(4);
  head.writeUInt16LE(1,p+4);head.writeUInt16LE(32,p+6);
  head.writeUInt32LE(b.length,p+8);head.writeUInt32LE(offset,p+12);
  offset+=b.length;
});
fs.writeFileSync('assets/viewzero.ico',Buffer.concat([head,...images]));
