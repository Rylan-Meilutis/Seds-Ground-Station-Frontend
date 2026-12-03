// Board SD files uploaded with no recording id (GroundStation26
// docs/integration/external-board-sd-format.md). Each File is streamed as the
// request body; nothing is read into an application buffer.
(()=>{
'use strict';
async function answer(response,name){
 const text=await response.text();
 try{const value=JSON.parse(text);if(value&&typeof value==='object'&&!Array.isArray(value))return value;}catch(_){}
 return {status:'error',file:name,message:'HTTP '+response.status+': '+text.slice(0,300)};
}
async function uploadAll(input,base,token,check,onRetire){
 if(typeof check!=='function'||typeof onRetire!=='function')throw Error('Upload owner is required');
 const files=[...(input?.files||[])];
 if(!files.length)throw Error('Choose one or more board SD files.');
 const controller=new AbortController();onRetire(()=>controller.abort());
 const headers=token?{Authorization:'Bearer '+token}:{};
 const results=[];
 for(const file of files){
  await check();
  const url=base+'/api/board_sd/uploads?filename='+encodeURIComponent(file.name);
  try{
   const response=await fetch(url,{method:'POST',headers:{...headers,'Content-Type':'text/csv'},body:file,signal:controller.signal});
   results.push(await answer(response,file.name));
  }catch(error){
   if(controller.signal.aborted)throw error;
   results.push({status:'error',file:file.name,message:String(error?.message||error)});
  }
 }
 await check();
 return JSON.stringify(results);
}
async function request(method,url,token,body,check,onRetire){
 if(typeof check!=='function'||typeof onRetire!=='function')throw Error('Upload owner is required');
 const controller=new AbortController();onRetire(()=>controller.abort());
 const headers=token?{Authorization:'Bearer '+token}:{};
 if(body!==null)headers['Content-Type']='application/json';
 await check();
 const response=await fetch(url,{method,headers,body:body===null?undefined:JSON.stringify(body),signal:controller.signal});
 if(response.status===204)return JSON.stringify({status:'dropped'});
 return JSON.stringify(await answer(response,''));
}
globalThis.GSBoardSdUpload={uploadAll,request};
})();
