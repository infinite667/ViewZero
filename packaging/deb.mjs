// Portable Debian package writer. Uses only Node's built-in modules.
import { readFileSync as read, writeFileSync, mkdirSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { execFileSync } from 'node:child_process';
// The torrent downloader is a program of its own, as on Windows.
execFileSync('cargo',['build','--release','--locked','--target-dir','target'],{cwd:'torrent',stdio:'inherit'});
const bin = read(process.argv[2] || 'target/release/viewzero');
if (bin.subarray(0,6).toString('hex') !== '7f454c460201' || bin.readUInt16LE(18)!==62)
  throw Error('Expected a 64-bit Linux x86 executable');
const version=read('Cargo.toml','utf8').match(/^version = "([^"]+)"/m)[1];
const control = `Package: viewzero
Version: ${version}
Architecture: amd64
Maintainer: Murat Mehmeti <248519373+infinite667@users.noreply.github.com>
Homepage: https://github.com/infinite667/ViewZero
Section: web
Priority: optional
Depends: libc6 (>= 2.35), libgcc-s1, libgtk-3-0 (>= 3.24) | libgtk-3-0t64, libglib2.0-0 | libglib2.0-0t64, libwebkit2gtk-4.1-0 (>= 2.40), libgstreamer1.0-0, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-plugins-bad, curl, openssl, python3, librsvg2-common, fonts-open-sans, pkexec | policykit-1
Recommends: gstreamer1.0-plugins-ugly
Description: Lightweight Rust browser with a native GTK interface
 Uses the system WebKitGTK engine and supports private windows.
`;
const desktop=`[Desktop Entry]
Type=Application
Name=ViewZero
Exec=viewzero %u
Icon=viewzero
Categories=Network;WebBrowser;
MimeType=text/html;application/xhtml+xml;application/pdf;application/xml;text/xml;image/svg+xml;image/webp;image/png;image/jpeg;image/gif;x-scheme-handler/http;x-scheme-handler/https;
Terminal=false
Actions=Private;

[Desktop Action Private]
Name=New private window
Exec=viewzero --private
`;
function tar(files){
 const parts=[];
 // dpkg does not create a missing folder unless the package lists it.
 const folders=new Set();
 for(const [name] of files) name.split('/').slice(0,-1).reduce((path,part)=>{folders.add(path+part+'/');return path+part+'/';},'');
 for(const [name,contents,mode=0o644] of [...[...folders].map(name=>[name,'',0o755]),...files]){
  const data=Buffer.from(contents), h=Buffer.alloc(512);
  const oct=(n,p,w)=>h.write(n.toString(8).padStart(w-1,'0'),p);
  h.write('./'+name);oct(mode,100,8);oct(0,108,8);oct(0,116,8);oct(data.length,124,12);oct(0,136,12);
  h.fill(32,148,156);h.write(name.endsWith('/')?'5':'0',156);h.write('ustar',257);h.write('00',263);
  oct(h.reduce((a,b)=>a+b,0),148,7);h[154]=0;
  parts.push(h,data,Buffer.alloc((512-data.length%512)%512));
 }
 return Buffer.concat([...parts,Buffer.alloc(1024)]);
}
const parts=[Buffer.from('!<arch>\n')];
function member(name,data){
 const fields = [[name,16],['0',12],['0',6],['0',6],['100644',8],[String(data.length),10]];
 parts.push(Buffer.from(fields.map(([s,n])=>s.padEnd(n)).join('')+'\x60\n'),data);
 if(data.length%2)parts.push(Buffer.from('\n'));
}
member('debian-binary',Buffer.from('2.0\n'));
member('control.tar.gz',gzipSync(tar([['control',control]]),{level:9}));
// Every Debian and Ubuntu can unpack xz, and it is a good part smaller.
const files=tar([['usr/bin/viewzero',bin,0o755],['usr/bin/viewzero-torrent',read('torrent/target/release/viewzero-torrent'),0o755],['usr/share/applications/viewzero.desktop',desktop],['usr/share/viewzero/dusk.jpg',read('assets/dusk.jpg')],['usr/share/icons/hicolor/scalable/apps/viewzero.svg',read('assets/viewzero.svg')]]);
member('data.tar.xz',execFileSync('xz',['-9e','-c'],{input:files,maxBuffer:1<<28}));
mkdirSync('dist',{recursive:true});
writeFileSync(`dist/viewzero_${version}_amd64.deb`, Buffer.concat(parts));
