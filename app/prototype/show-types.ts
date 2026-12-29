// PROTOTYPE (#10888): prints the types behind a command: node prototype/show-types.ts <command>...
import { readFileSync } from "node:fs";
import ts from "typescript";
const f = ts.createSourceFile("b.ts", readFileSync("src/bindings.ts","utf8"), 99, true);
const T=new Map<string,string>(); const pr=ts.createPrinter({removeComments:true});
f.forEachChild(n=>{ if(ts.isTypeAliasDeclaration(n)) T.set(n.name.text, pr.printNode(4,n,f).replace(/\s+/g," "))});
const C=new Map<string,string>();
const walk=(n:ts.Node)=>{ if(ts.isPropertyAssignment(n)&&ts.isIdentifier(n.name)){const s=pr.printNode(4,n,f).replace(/\s+/g," ");const m=s.match(/__TAURI_INVOKE.*?\("([a-z0-9_]+)"/); if(m) C.set(m[1],s)} n.forEachChild(walk)}; walk(f);
const seen=new Set<string>();
const show=(s:string,d:number)=>{ if(d>+(process.env.D??6))return; for(const m of s.matchAll(/\b[A-Z]\w+\b/g)) if(T.has(m[0])&&!seen.has(m[0])){seen.add(m[0]);console.log("  "+T.get(m[0]));show(T.get(m[0])!,d+1)}};
for(const a of process.argv.slice(2)){const s=C.get(a)??T.get(a)??"??"+a; console.log("## "+s.slice(0,1500)); show(s,0)}
