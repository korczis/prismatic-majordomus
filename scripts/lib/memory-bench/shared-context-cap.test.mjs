import test from 'node:test';import assert from 'node:assert/strict';
import {capBlocks,withCap} from './shared-context-cap.mjs';import {synthesisMessage} from './prompts.mjs';
const rows=['a','Žluťoučký 🦊','😀😀','', 'last'].map((text,seq)=>({text,seq}));
test('all caps respect real rendered prompt; no partial UTF-8 characters',()=>{for(let n=2;n<128;n++){const {kept,used}=capBlocks(rows,n);const texts=kept.map(b=>b.text);assert.equal(Buffer.byteLength(synthesisMessage(texts,'x'))-Buffer.byteLength(synthesisMessage([],'x')),used);assert.ok(used<=n);assert.ok(texts.every(t=>!t.includes('\ufffd')));}});
test('both sides have the same packing rule; oversized first record keeps prefix',async()=>{const a={async open(){return {async read(){return {memories:[{seq:null,text:'abcde'}]};}};}};const r=await (await withCap(a,5).open({})).read('test');assert.deepEqual(r.memories,[{seq:null,text:'abc'}]);assert.equal(r.trace.cap.used,5);assert.match(r.trace.cap.context_sha256,/^[a-f0-9]{64}$/);});
test('bad caps and non-text blocks fail',()=>{for(const bad of [0,-5,2.1,100000])assert.throws(()=>capBlocks([],bad));assert.throws(()=>capBlocks([{text:null}],10));});
