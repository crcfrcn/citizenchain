import {useCallback,useEffect,useState} from 'react';
import {t} from 'i18next';
import {sanitizeError} from '../client/tauri';
import {offbankApi,OffbankFailure,registrationError,waitOffbank} from './api';
import {clearPendingRegistration,OffbankAddPage,pendingRegistration} from './register';
import {OffbankInstitutionDetailPage} from './detail';
import {OffbankAssignmentsPage} from './assignments';
import {OffbankSettings} from './settings';
import {OtherAccountsListPage} from './accounts';
import type {OffbankView} from './types';
import './styles.css';

// 本机 PeerId 的最终登记是唯一入口，避免浏览器收藏与链上状态不一致。
export function OffbankSection() {
  const [cid,setCid]=useState<string|null|undefined>();
  const [view,setView]=useState<OffbankView>({kind:'detail'});
  const [adding,setAdding]=useState(false);
  const [error,setError]=useState('');
  const [revision,refresh]=useState(0);
  const reload=useCallback(()=>{setView({kind:'detail'});refresh(n=>n+1);},[]);

  useEffect(()=>{
    if(adding)return;
    let active=true;
    let retry:ReturnType<typeof setTimeout>|undefined;
    setError('');
    const load=async()=>{
      try {
        const registered=await offbankApi.settingsCid();
        if(!active)return;
        const pending=pendingRegistration();
        if(registered){
          if(pending?.cid===registered)clearPendingRegistration(pending.hash);
          setCid(registered);
          return;
        }
        setCid(null);
        if(!pending)return;
        const peer=await offbankApi.queryLocalPeerId();
        if(!active)return;
        if(peer!==pending.peer)return;
        try {
          await waitOffbank(pending.hash,pending.cursor,['registered']);
          if(!active)return;
          clearPendingRegistration(pending.hash);
          setCid(pending.cid);
        } catch(e) {
          if(!active)return;
          if(e instanceof OffbankFailure){clearPendingRegistration(pending.hash);setError(registrationError(e));}
          else retry=setTimeout(load,3000);
        }
      } catch(e) {
        if(active){setCid(undefined);setError(sanitizeError(e));}
      }
    };
    void load();
    return ()=>{active=false;clearTimeout(retry);};
  },[adding,revision]);

  const home=()=>setView({kind:'detail'});
  const showError=error&&<p role="alert">{error}</p>;
  return <div className="governance-section offbank-section">
    {cid===undefined&&(error?<>{showError}<button type="button" onClick={reload}>重试</button></>:<p role="status">加载中…</p>)}
    {cid===null&&<>
      <div className="institution-list-header">
        <h2>{t("清算行")}</h2>
        <button type="button" className="primary-button" disabled={!!pendingRegistration()} onClick={()=>setAdding(true)}>添加清算行</button>
      </div>
      {!adding&&pendingRegistration()&&<p role="status">等待链上最终性</p>}
      {showError}
    </>}
    {cid&&view.kind==='detail'&&<OffbankInstitutionDetailPage key={cid} cidNumber={cid} onBack={reload}
      onOpenOtherAccounts={detail=>setView({kind:'other-accounts-list',otherAccounts:detail.otherAccounts})}
      onOpenAssignments={detail=>setView({kind:'assignments',roles:detail.roles})}
      onSettings={()=>setView({kind:'settings'})}/>}
    {cid&&view.kind==='other-accounts-list'&&<OtherAccountsListPage cidNumber={cid} otherAccounts={view.otherAccounts} onBack={home}/>}
    {cid&&view.kind==='assignments'&&<OffbankAssignmentsPage roles={view.roles} onBack={home}/>}
    {cid&&view.kind==='settings'&&<OffbankSettings cid={cid} onBack={home}/>}
    {adding&&<OffbankAddPage onClose={()=>setAdding(false)} onRegistered={registered=>{
      setCid(registered);setView({kind:'detail'});setAdding(false);
    }}/>}
  </div>;
}
