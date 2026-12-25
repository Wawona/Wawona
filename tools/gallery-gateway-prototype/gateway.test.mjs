import {test} from "node:test";
import assert from "node:assert/strict";
import {transition,initial,messageLocator,mayAcknowledge,INTENTS,ROTATE_MS} from "./gateway.mjs";
const config={guild:"100000000000000001",channel:"100000000000000002"};
const attachment={id:"100000000000000003",content_type:"image/png",size:100,width:10,height:10,url:"https://synthetic.invalid/private"};
const message={id:"100000000000000004",guild_id:config.guild,channel_id:config.channel,author:{bot:false},content:"not retained",attachments:[attachment],reactions:[]};
const ready={op:0,t:"READY",s:1,d:{session_id:"fixture-session",resume_gateway_url:"wss://gateway-us-east1-b.discord.gg"}};
const state=transition(initial(),ready,config).state;
test("exact guild and channel only, image metadata only",()=>{
 assert.deepEqual(messageLocator(message,config),{message:message.id,attachments:[attachment.id]});
 for(const mod of [{guild_id:"100000000000000005"},{channel_id:"100000000000000005"},{author:{bot:true}},{webhook_id:"100000000000000005"},{attachments:[{...attachment,content_type:"text/plain"}]}]) assert.equal(messageLocator({...message,...mod},config),null);
});
test("sanitized outbox, sequence and resume",()=>{
 const r=transition(state,{op:0,t:"MESSAGE_CREATE",s:2,d:message},config);
 assert.equal(r.state.seq,2);assert.equal(r.commands[0].type,"enqueue");
 assert(!JSON.stringify(r).includes("private"));assert(!JSON.stringify(r).includes("caption"));assert(!JSON.stringify(r).includes("not retained"));
 assert.deepEqual(transition(r.state,{op:0,t:"MESSAGE_CREATE",s:2,d:message},config).commands,[]);
 const h=transition(r.state,{op:10,d:{heartbeat_interval:41250}},config);
 assert.equal(h.commands[1].type,"resume");assert.equal(h.commands[1].seq,2);
});
test("previous sequence gaps request catchup, no duplicate dispatch",()=>{
 const r=transition(state,{op:0,t:"MESSAGE_CREATE",s:4,d:message},config);
 assert.deepEqual(r.commands.map(c=>c.type),["catchup","enqueue"]);
});
test("invalid session resets resume and requires catch-up",()=>{
 const r=transition(state,{op:9,d:false},config);assert.deepEqual(r.state,initial());assert.equal(r.commands[0].type,"catchup");
 assert.equal(transition(state,{op:9,d:true},config).state.session,state.session);
});
test("refuse non-Discord or malformed resume addresses",()=>{
 for(const url of ["wss://other.invalid/","wss://discord.gg/","wss://gateway.discord.gg:123/","wss://user@gateway.discord.gg/","wss://gateway.discord.gg/?secret=x"]) {
  const r=transition(initial(),{...ready,d:{...ready.d,resume_gateway_url:url}},config);
  assert.equal(r.state.resume,null);
 }
});
test("a fresh witness requires same image and no own status",()=>{
 const expected=messageLocator(message,config);
 assert(mayAcknowledge(message,config,expected));
 for(const name of ["👀","✅","⏳"])assert(!mayAcknowledge({...message,reactions:[{me:true,emoji:{name}}]},config,expected));
 assert(mayAcknowledge({...message,reactions:[{me:false,emoji:{name:"✅"}}]},config,expected));
 assert(!mayAcknowledge({...message,attachments:[]},config,expected));assert(!mayAcknowledge({...message,reactions:undefined},config,expected));
});
test("first helIo identifies only minimal intents",()=>{
 const r=transition(initial(),{op:10,d:{heartbeat_interval:40000}},config);
 assert.equal(r.commands[1].intents,INTENTS);assert.equal(INTENTS,33280);assert(ROTATE_MS<900000);
});
