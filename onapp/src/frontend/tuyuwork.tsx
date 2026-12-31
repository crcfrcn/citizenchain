// 机构主机签发员工的一次性配对码，并按设备撤销权限。
import {useEffect, useState} from 'react';
import {Alert, Button, Checkbox, Input, QRCode, Space} from 'antd';

export type TuyuWorkLabels = {account:string; charge?:string; charging?:string; basic:string};

type Device = {grantId:string; personCid:string; userName:string; paired:boolean; canCharge:boolean};

async function tuyuwork<T>(path:string, body?:unknown): Promise<T> {
  const response=await fetch('/api/onapp/tuyuwork'+path,body===undefined?{}:{
    method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body),
  });
  if(response.status===204) return undefined as T;
  const result=await response.json();
  if(!response.ok) throw Error(result.message??'员工设备操作失败');
  return result;
}

export function TuyuWorkManagement({labels, workbench}: {labels:TuyuWorkLabels;workbench:string}) {
  const [cid,setCid]=useState('');
  const [name,setName]=useState('');
  const [canCharge,setCanCharge]=useState(false);
  const [devices,setDevices]=useState<Device[]>([]);
  const [code,setCode]=useState('');
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  const load=async()=>setDevices((await tuyuwork<{devices:Device[]}>('/devices')).devices);
  useEffect(()=>{void load().catch(cause=>setError(String(cause)));},[]);
  async function issue() {
    setError('');setBusy(true);setCode('');
    try {
      const result=await tuyuwork('/devices',{personCid:cid.trim(),userName:name.trim(),canCharge:Boolean(labels.charge)&&canCharge});
      setCode(JSON.stringify(result));
      await load();
    } catch(cause){setError(String(cause));} finally{setBusy(false);}
  }
  async function revoke(id:string) {
    setError('');setBusy(true);
    try {await tuyuwork('/devices/'+encodeURIComponent(id)+'/revoke',{});setCode('');await load();}
    catch(cause){setError(String(cause));} finally{setBusy(false);}
  }
  return <Space direction="vertical">
    <h2>途遇工作端</h2>
    {error&&<Alert type="error" message={error}/>}
    <label>员工 CID<Input value={cid} onChange={e=>setCid(e.currentTarget.value)}/></label>
    <label>{labels.account}<Input value={name} onChange={e=>setName(e.currentTarget.value)}/></label>
    {labels.charge&&<Checkbox checked={canCharge} onChange={e=>setCanCharge(e.target.checked)}>{labels.charge}</Checkbox>}
    <Button type="primary" loading={busy} disabled={!cid.trim()||!name.trim()} onClick={()=>void issue()}>生成配对码</Button>
    {code&&<><QRCode value={code} size={246}/><label>一次性配对码<Input.TextArea value={code} readOnly/></label></>}
    <ul>{devices.map(device=><li key={device.grantId}>
      {device.userName} · {device.personCid} · {device.paired?'已配对':'待配对'} · {device.canCharge&&labels.charging?labels.charging:labels.basic}
      <Button disabled={busy} onClick={()=>void revoke(device.grantId)}>撤销</Button>
    </li>)}</ul>
    <a href={workbench}>进入工作台</a>
  </Space>;
}
