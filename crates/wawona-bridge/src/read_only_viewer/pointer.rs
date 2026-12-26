//! Native viewer-side pointer admission and bounded dispatch. The server's
//! shared SeatQueue remains the authoritative generation/scope/lease owner.
use crate::SeatRequest;
use std::{collections::VecDeque, sync::Mutex};

const MAX_PENDING: usize = 32;
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerStatus {
    Unavailable = 0,
    Ready = 1,
    Pending = 2,
    Granted = 3,
    Denied = 4,
    Revoking = 5,
}
#[derive(Default)]
struct Queue {
    available: bool,
    geometry: Option<(u32,u32)>,
    status: Option<PointerStatus>,
    held: bool,
    commands: VecDeque<Command>,
}
enum Command {
    Claim { token: String, width:u32,height:u32 },
    Move { x:u32,y:u32,width:u32,height:u32 },
    Button { x:u32,y:u32,width:u32,height:u32,pressed:bool },
    Release,
}
impl Queue {
    fn state(&self)->PointerStatus { self.status.unwrap_or(PointerStatus::Unavailable) }
    fn release(&mut self){
        if matches!(self.state(),PointerStatus::Pending|PointerStatus::Granted|PointerStatus::Revoking){
            self.commands.clear();
            self.commands.push_back(Command::Release);
            self.status=Some(PointerStatus::Revoking);
        }
        self.held=false;
    }
    fn reset(&mut self, denied:bool){
        self.commands.clear();self.held=false;
        self.status=Some(if self.available&&self.geometry.is_some(){
            if denied {PointerStatus::Denied}else{PointerStatus::Ready}
        }else{PointerStatus::Unavailable});
    }
    fn valid(&self,x:u32,y:u32,width:u32,height:u32)->bool{
        self.state()==PointerStatus::Granted && self.geometry==Some((width,height)) &&
            x<width && y<height
    }
    fn push(&mut self, command:Command)->bool{
        if self.commands.len()>=MAX_PENDING{
            self.release(); return false;
        }
        self.commands.push_back(command); true
    }
}
#[derive(Default)]
pub struct PointerControl(Mutex<Queue>);
impl PointerControl {
    pub fn status(&self)->PointerStatus{
        self.0.lock().map_or(PointerStatus::Unavailable,|q|q.state())
    }
    pub fn claim(&self,token:String,width:u32,height:u32)->bool{
        if !super::token_valid(&token){return false;}
        let Ok(mut q)=self.0.lock() else{return false};
        if !matches!(q.state(),PointerStatus::Ready|PointerStatus::Denied)
            || q.geometry!=Some((width,height)) || !q.commands.is_empty(){return false;}
        q.status=Some(PointerStatus::Pending);
        q.push(Command::Claim{token,width,height})
    }
    pub fn motion(&self,x:u32,y:u32,width:u32,height:u32)->bool{
        let Ok(mut q)=self.0.lock() else{return false};
        if !q.valid(x,y,width,height){return false;}
        if matches!(q.commands.back(),Some(Command::Move{..})){q.commands.pop_back();}
        q.push(Command::Move{x,y,width,height})
    }
    pub fn button(&self,x:u32,y:u32,width:u32,height:u32,pressed:bool)->bool{
        let Ok(mut q)=self.0.lock() else{return false};
        if !q.valid(x,y,width,height)||q.held==pressed{return false;}
        if q.push(Command::Button{x,y,width,height,pressed}){q.held=pressed;true}else{false}
    }
    pub fn release(&self){
        if let Ok(mut q)=self.0.lock(){q.release();}
    }
    pub(super) fn welcome(&self,available:bool){
        if let Ok(mut q)=self.0.lock(){q.available=available;q.reset(false);}
    }
    pub(super) fn frame(&self,dimensions:(u32,u32)){
        if let Ok(mut q)=self.0.lock(){
            if q.geometry!=Some(dimensions){
                q.release();
                q.geometry=Some(dimensions);
                if q.state()!=PointerStatus::Revoking{q.reset(false);}
            }
        }
    }
    pub(super) fn grant(&self,dimensions:(u32,u32))->bool{
        let Ok(mut q)=self.0.lock() else{return false};
        if q.state()!=PointerStatus::Pending||q.geometry!=Some(dimensions){
            q.release();return false;
        }
        q.status=Some(PointerStatus::Granted);true
    }
    pub(super) fn released(&self,denied:bool){
        if let Ok(mut q)=self.0.lock(){q.reset(denied);}
    }
    pub(super) fn close(&self){
        if let Ok(mut q)=self.0.lock(){*q=Queue::default();}
    }
    /// Take only one still-admitted command at a time. No token or stale
    /// geometry may leak to an unrelated producer/session.
    pub(super) fn next(&self,lease:Option<u64>,view_token:&str)->Option<SeatRequest>{
        let mut q=self.0.lock().ok()?;
        while let Some(cmd)=q.commands.pop_front(){
            match cmd{
                Command::Claim{token,width,height} if q.state()==PointerStatus::Pending
                    && q.geometry==Some((width,height)) && lease.is_none()=>{
                        if token==view_token{q.reset(true);continue}
                        return Some(SeatRequest::ClaimPointer{token,width,height});
                    }
                Command::Move{x,y,width,height} if q.valid(x,y,width,height)=>{
                    if let Some(lease)=lease{return Some(SeatRequest::MovePointer{lease,x,y});}
                }
                Command::Button{x,y,width,height,pressed} if q.valid(x,y,width,height)=>{
                    if let Some(lease)=lease{return Some(SeatRequest::PointerButton{lease,x,y,pressed});}
                }
                Command::Release=>return Some(SeatRequest::ReleasePointer),
                _=>{}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn pointer_requires_visible_geometry_separate_grant_and_ordered_transitions(){
        let p=PointerControl::default();p.welcome(true);
        assert_eq!(p.status(),PointerStatus::Unavailable);
        p.frame((96,64));
        assert_eq!(p.status(),PointerStatus::Ready);
        assert!(!p.motion(1,1,96,64));
        assert!(!p.claim("synthetic_pointer_token".into(),95,64));
        assert!(p.claim("synthetic_view_token".into(),96,64));
        assert!(p.next(None,"synthetic_view_token").is_none());
        assert_eq!(p.status(),PointerStatus::Denied);
        assert!(p.claim("synthetic_pointer_token".into(),96,64));
        assert!(matches!(p.next(None,"synthetic_view_token"),Some(SeatRequest::ClaimPointer{width:96,height:64,..})));
        assert!(!p.button(1,1,96,64,true));
        assert!(p.grant((96,64)));
        assert!(!p.motion(96,1,96,64));
        assert!(p.motion(1,2,96,64));assert!(p.motion(2,3,96,64));
        assert!(p.button(2,3,96,64,true));assert!(!p.button(2,3,96,64,true));
        assert!(p.button(2,3,96,64,false));
        assert!(matches!(p.next(Some(42),"synthetic_view_token"),Some(SeatRequest::MovePointer{lease:42,x:2,y:3})));
        assert!(matches!(p.next(Some(42),"synthetic_view_token"),Some(SeatRequest::PointerButton{pressed:true,..})));
        assert!(matches!(p.next(Some(42),"synthetic_view_token"),Some(SeatRequest::PointerButton{pressed:false,..})));
        assert!(p.button(1,1,96,64,true));
        p.frame((120,80));
        assert_eq!(p.status(),PointerStatus::Revoking);
        assert!(!p.motion(1,1,96,64));
        assert!(matches!(p.next(Some(42),"synthetic_view_token"),Some(SeatRequest::ReleasePointer)));
        p.released(false); assert_eq!(p.status(),PointerStatus::Ready);
        assert!(!p.claim("synthetic_pointer_token".into(),96,64));
    }
    #[test]
    fn overflow_and_cancel_never_replay_a_held_button(){
        let p=PointerControl::default(); p.welcome(true);p.frame((20,20));
        assert!(p.claim("synthetic_pointer_token".into(),20,20));
        p.next(None,"synthetic_view_token");assert!(p.grant((20,20)));
        for i in 0..MAX_PENDING{assert!(p.button(1,1,20,20,i%2==0));}
        assert!(!p.button(1,1,20,20,true));
        assert_eq!(p.status(),PointerStatus::Revoking);
        assert!(matches!(p.next(Some(1),"synthetic_view_token"),Some(SeatRequest::ReleasePointer)));
        assert!(p.next(Some(1),"synthetic_view_token").is_none());
        p.released(false);p.close();assert_eq!(p.status(),PointerStatus::Unavailable);
    }
}
