// made-up fingers, in the order a real tablet sends them: pointerdown, touchstart, pointermove, touchmove, pointerup, touchend
// Load it in the page and call e.g. await T([[1,[440,420],[520,420]],[2,[740,420],[660,420]]]): a pinch. A page that should think it is on an iPad needs navigator.maxTouchPoints 5 before it starts.
window.W=ms=>new Promise(r=>setTimeout(r,ms)); window.cv=document.querySelector('canvas');
cv.setPointerCapture=()=>{}; cv.releasePointerCapture=()=>{};
window.tt=(id,x,y)=>new Touch({identifier:id,target:cv,clientX:x,clientY:y});
window.pe=(t,id,x,y,first)=>cv.dispatchEvent(new PointerEvent(t,{pointerType:'touch',pointerId:id+10,isPrimary:first,button:t=='pointermove'?-1:0,buttons:t=='pointerup'?0:1,clientX:x,clientY:y,bubbles:true,cancelable:true}));
window.send=(t,all,ch)=>cv.dispatchEvent(new TouchEvent(t,{touches:all,targetTouches:all,changedTouches:ch,bubbles:true,cancelable:true}));
window.T=async(f,n=20,late=30,firstUp=false)=>{let on=[];for(const [id,a] of f){const t=tt(id,...a);on.push(t);pe('pointerdown',id,...a,on.length==1);send('touchstart',on,[t]);await W(late);}
 for(let i=1;i<=n;i++){on=f.map(([id,a,b])=>tt(id,a[0]+(b[0]-a[0])*i/n,a[1]+(b[1]-a[1])*i/n));on.forEach((t,k)=>pe('pointermove',t.identifier,t.clientX,t.clientY,k==0));send('touchmove',on,on);await W(16);}
 while(on.length){const t=firstUp?on.shift():on.pop();pe('pointerup',t.identifier,t.clientX,t.clientY,t.identifier==f[0][0]);send('touchend',on,[t]);await W(12);}await W(700);};
