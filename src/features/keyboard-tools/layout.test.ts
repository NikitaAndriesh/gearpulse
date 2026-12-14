import assert from "node:assert/strict";
import test from "node:test";
import { layoutFor, presetKeys, physicalCode, descriptorHint, remember, loadLayout, saveLayout, driverLayout } from "./layout.ts";

const initial = {seen:[]};
const keys = (seen:string[]) => layoutFor({seen});
test("presets have unique keys, physical widths and distinct ISO geometry",()=>{
  for(const [size,n] of [["full",104],["tkl",87],["75",82],["65",68],["60",61]] as const){
    for(const iso of [false,true]){
      const cells=presetKeys({size,iso});
      assert.equal(new Set(cells.map(k=>k.code)).size,n+Number(iso),size);
      assert.equal(cells.find(k=>k.code==="Space")?.w,6.25);
      assert.equal(cells.find(k=>k.code==="Backspace")?.w,2);
      assert.equal(cells.find(k=>k.code==="Enter")?.h,iso?2:1);
    }
  }
});
test("generic descriptors cannot identify a layout, selective NKRO maps can",()=>{
  assert.equal(descriptorHint(Array.from({length:256},(_,i)=>i)),undefined);
  assert.equal(descriptorHint([224,225,226]),undefined);
  assert.equal(descriptorHint(Array.from({length:54},(_,i)=>i+4))?.size,"60");
});
test("automatic growth, extras and explicit learning never invent tested keys",()=>{
  assert.equal(keys([]).source,"guess");
  assert.equal(keys(["Numpad3"]).size,"full");
  assert.equal(keys(["IntlBackslash"]).iso,true);
  assert.deepEqual(keys(["F13","AudioVolumeUp"]).extras,["F13","AudioVolumeUp"]);
  const exact=layoutFor({seen:["KeyA","KeyQ","F18"],learned:true});
  assert.deepEqual(exact.cells.map(k=>k.code),["KeyQ","KeyA"]);
  assert.deepEqual(exact.extras,["F18"]);
});
test("manual overrides driver, then model, descriptor and observed keys",()=>{
  const report={size:"65",iso:true,source:"vial",cells:[{code:"KeyA",x:0,y:0,w:1,h:1}]} as const;
  const hints={report,model:"Keychron Q1 Pro",usages:Array.from({length:54},(_,i)=>i+4)};
  const state={seen:["Numpad0"]};
  assert.equal(layoutFor({...state,choice:{size:"60",iso:false}},hints).size,"60");
  assert.equal(layoutFor(state,hints).source,"vial");
  assert.equal(layoutFor(state,hints).cells.length,1);
  assert.equal(layoutFor(state,{...hints,report:undefined}).size,"75");
  assert.equal(layoutFor(initial,{usages:hints.usages}).source,"descriptor");
  assert.equal(layoutFor(state,{usages:hints.usages}).size,"full");
  assert.ok(layoutFor(state,{model:"Wooting 60HE"}).extras.includes("Numpad0"));
  assert.equal(layoutFor(initial,{model:"Logitech G915 TKL"}).size,"tkl");
  assert.equal(layoutFor(initial,{model:"Keychron K3 Pro"}).size,"75");
  assert.equal(layoutFor(initial,{model:"Razer Huntsman Mini"}).size,"60");
});
test("a completed compact key set retains compact arrow geometry and grows when new keys appear",()=>{
  const state={seen:presetKeys({size:"65",iso:false}).map(cell=>cell.code),learned:true};
  assert.equal(layoutFor(state).size,"65");
  assert.equal(layoutFor(state).cells.find(cell=>cell.code==="ArrowRight")?.x,15);
  assert.equal(layoutFor(remember(state,"Numpad0")).size,"full");
});
test("Windows modifiers, Num Lock navigation and extended Enter have physical identities",()=>{
  assert.equal(physicalCode(16,54,false),"ShiftRight");
  assert.equal(physicalCode(17,29,true),"ControlRight");
  assert.equal(physicalCode(13,28,true),"NumpadEnter");
  assert.equal(physicalCode(37,75,false),"Numpad4");
  assert.equal(physicalCode(37,75,true),"ArrowLeft");
});
test("preferences survive reload by normalized VID/PID, without a typing history",()=>{
  const data=new Map<string,string>();
  const storage={getItem:(k:string)=>data.get(k)??null,setItem:(k:string,v:string)=>data.set(k,v)};
  const state=remember(remember(remember(initial,"KeyZ"),"KeyA"),"KeyZ");
  saveLayout("1a2c:4fe8",{...state,choice:{size:"65",iso:true}},storage);
  assert.deepEqual(loadLayout("1A2C:4FE8",storage),{seen:["KeyA","KeyZ"],choice:{size:"65",iso:true}});
  assert.deepEqual(loadLayout("046D:0001",storage),initial);
  saveLayout("1A2C:4FE8",{...state,learned:true},storage);
  assert.equal(loadLayout("1A2C:4FE8",storage).learned,true);
  assert.deepEqual(loadLayout("1A2C:4FE8",{getItem:()=>"{bad"}),initial);
});
test("active Vial and VIA definitions supply physical coordinates and layer zero codes",()=>{
  const definition={keys:[{row:0,col:0,x:1.25,y:0,w:2,h:1,r:0,rx:0,ry:0}],optionKeys:{},matrix:{rows:1,cols:1}};
  for(const source of ["vial","via"]){
    const result=driverLayout({via:{definition,definitionSource:source,keymap:[[4]],layoutChoices:[]}});
    assert.equal(result?.source,source);
    assert.equal(result?.cells[0]?.code,"KeyA");
    assert.equal(result?.cells[0]?.w,2);
  }
});
