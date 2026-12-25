// Pure gateway intake adapter. No live transport, credentials, or deployment.
// Host must serialize callbacks and atomically persist transition.state + outbox.
export const INTENTS = (1 << 9) | (1 << 15); // GUILD_MESSAGES + MESSAGE_CONTENT
export const ROTATE_MS = 13 * 60 * 1000;
const snowflake = s => typeof s === "string" && /^[0-9]{17,20}$/.test(s);
const imageMime = /^(image\/(png|jpeg|webp|gif|avif))$/i;
const validAttachment = a => a && snowflake(a.id) &&
  typeof a.content_type === "string" && imageMime.test(a.content_type) &&
  Number.isSafeInteger(a.size) && a.size > 0 &&
  Number.isSafeInteger(a.width) && a.width > 0 &&
  Number.isSafeInteger(a.height) && a.height > 0;
export function messageLocator(message, config) {
  if (!message || !snowflake(config.channel) || !snowflake(config.guild) ||
      message.channel_id !== config.channel || message.guild_id !== config.guild ||
      !snowflake(message.id) || !message.author || message.author.bot === true || message.webhook_id ||
      !Array.isArray(message.attachments)) return null;
  const attachments = [...new Set(message.attachments.filter(validAttachment).map(a=>a.id))].sort();
  return attachments.length ? {message:message.id, attachments} : null;
}
export function initial() {
  return { seq:null, session:null, resume:null, catchup:true };
}
function safeResume(url) {
  try {
    const u=new URL(url);
    if (u.protocol!=="wss:" || u.username || u.password || u.port ||
      !/^gateway(?:-[a-z0-9-]+)?\.discord\.gg$/.test(u.hostname) ||
      u.pathname!=="/" || u.hash || u.search) return null;
    return u.origin;
  } catch { return null; }
}
export function transition(state, packet, config) {
  if (!packet || !Number.isInteger(packet.op)) return {state,commands:[]};
  const result={state:{...state},commands:[]};
  const s=result.state, cmd=result.commands;
  switch (packet.op) {
    case 10: {
      const ms=packet.d?.heartbeat_interval;
      if(!Number.isSafeInteger(ms)||ms<1000||ms>300000) {cmd.push({type:"reconnect"});break;}
      cmd.push({type:"heartbeat-start",interval:ms});
      cmd.push(s.session && s.resume && Number.isSafeInteger(s.seq)
        ? {type:"resume",session:s.session,seq:s.seq}
        : {type:"identify",intents:INTENTS});
      break;
    }
    case 11: cmd.push({type:"heartbeat-ack"});break;
    case 1: cmd.push({type:"heartbeat",seq:s.seq});break;
    case 7: cmd.push({type:"reconnect",resume:true});break;
    case 9:
      if(packet.d!==true){Object.assign(s,initial());cmd.push({type:"catchup"});}
      cmd.push({type:"reconnect",resume:packet.d===true,invalidSession:true});
      break;
    case 0:
      if(!Number.isSafeInteger(packet.s)||packet.s<0)break;
      if(packet.t==="READY") {
        const session=packet.d?.session_id, resume=safeResume(packet.d?.resume_gateway_url);
        if(typeof session!=="string"||!session.length||session.length>256||!resume) {
          Object.assign(s,initial());cmd.push({type:"catchup"},{type:"reconnect",resume:false});break;
        }
        Object.assign(s,{seq:packet.s,session,resume,catchup:true});
        cmd.push({type:"catchup"});break;
      }
      if(s.seq!==null&&packet.s<=s.seq)break;
      if(s.seq!==null&&packet.s!==s.seq+1){s.catchup=true;cmd.push({type:"catchup"});}
      s.seq=packet.s;
      if(packet.t==="MESSAGE_CREATE") {
        const locator=messageLocator(packet.d,config);
        if(locator)cmd.push({type:"enqueue",locator});
      } else if(packet.t==="RESUMED"&&s.catchup)cmd.push({type:"catchup"});
      break;
  }
  return result;
}
// REST witness must be refreshed after durable enqueue and before mutation.
// The sole authoritative writer must hold its serialized lease; never delete reactions.
export function mayAcknowledge(message, config, expected) {
  const refreshed=messageLocator(message,config);
  return Boolean(refreshed && refreshed.message===expected.message &&
    expected.attachments.some(id=>refreshed.attachments.includes(id)) &&
    Array.isArray(message.reactions) &&
    !message.reactions.some(r=>r.me===true && ["👀","✅","⏳"].includes(r.emoji?.name)));
}
