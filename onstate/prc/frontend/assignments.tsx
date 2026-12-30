import { useEffect, useRef, useState } from 'react';
import { CitizenSignatureModal, DirectOperationDialogs, DirectoryCard, DirectoryPager, IdentityCidText, formatBalance, tryEncodeCc58,
  request, useAssignmentPage, useGovernancePublicRead, type PublicInstitutionRoster } from '@citizenchain/onstate-platform';
import './assignments.css';

const office = '委员';
const roleCode = 'COMMITTEE_MEMBER';

function dateLabel(day: number) {
  if (!day) return '';
  const date = new Date(day * 86_400_000);
  if (!Number.isFinite(date.getTime())) return '';
  const month = String(date.getUTCMonth() + 1).padStart(2, '0');
  const dayOfMonth = String(date.getUTCDate()).padStart(2, '0');
  return [date.getUTCFullYear(), month, dayOfMonth].join('/');
}

function termLabel(required: boolean, start: number, end: number) {
  if (!required) return '无固定任期';
  if (!start && !end) return '待写入';
  return (dateLabel(start) || '—') + '-' + (dateLabel(end) || '—');
}

type ActivationChallenge = { requestId: string; requestJson: string };
type PendingActivation = ActivationChallenge & { person: string; expires: number };

/** 按节点的席位顺序展示；只有点击已任职席位的激活按钮才向节点申请签名。 */
export function ReserveAssignments({ base, cid }: { base: string; cid: string }) {
  const [revision, setRevision] = useState(0);
  const [pending, setPending] = useState<PendingActivation>();
  const [working, setWorking] = useState(false);
  const [error, setError] = useState('');
  const [seconds, setSeconds] = useState(0);
  const operation = useRef<AbortController | null>(null);
  useEffect(() => () => operation.current?.abort(), []);
  useEffect(() => {
    if (!pending) return;
    const tick = () => setSeconds(Math.max(0, Math.ceil(pending.expires - Date.now() / 1000)));
    tick();
    const timer = setInterval(tick, 1000);
    return () => clearInterval(timer);
  }, [pending]);
  const query = new URLSearchParams({view: 'roster', cid}).toString();
  const result = useGovernancePublicRead<PublicInstitutionRoster>(base, query, revision, true);
  const endpoint = base + '/activation?' + new URLSearchParams({ cid });

  async function send<T>(body: object) {
    const controller = new AbortController();
    operation.current = controller;
    setWorking(true);
    setError('');
    try {
      return await request<T>(endpoint, {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
        signal: AbortSignal.any([controller.signal, AbortSignal.timeout(45000)]),
      });
    } catch (reason) {
      if (!controller.signal.aborted) setError(reason instanceof Error ? reason.message : String(reason));
      return undefined;
    } finally {
      operation.current = null;
      if (!controller.signal.aborted) setWorking(false);
    }
  }

  async function begin(person: string) {
    if (operation.current || pending) return;
    const challenge = await send<ActivationChallenge>({ action: 'begin', person });
    if (!challenge) return;
    try {
      const data = JSON.parse(challenge.requestJson);
      if (data.i !== challenge.requestId || !Number.isSafeInteger(data.e) || data.e <= Date.now() / 1000) {
        throw new Error('挑战无效');
      }
      setSeconds(Math.ceil(data.e - Date.now() / 1000));
      setPending({ ...challenge, expires: data.e, person });
    } catch {
      setError('激活签名请求无效或已过期');
    }
  }

  async function verify(response: string) {
    if (!pending || operation.current || error || pending.expires <= Date.now() / 1000) return;
    const receipt = await send<{ activated: boolean }>({
      action: 'verify', person: pending.person, request_id: pending.requestId, response,
    });
    if (receipt?.activated === true) {
      setPending(undefined);
      setRevision(value => value + 1);
    } else if (receipt) setError('未收到有效的激活回执');
  }
  const roster = result?.data;
  const { start, end, pagination } = useAssignmentPage(roster?.seats ?? 0, cid);
  if (!result) return <DirectoryCard title={office + '列表'}><p role="status">正在读取任职名单</p></DirectoryCard>;
  if (result.error || !roster || roster.cid !== cid || roster.roleCode !== roleCode
    || !Number.isSafeInteger(roster.seats) || roster.seats <= 0 || roster.assignments.length > roster.seats) {
    return <DirectoryCard title={office + '列表'}><p role="alert">{result.error || '机构席位数据不可用'}</p></DirectoryCard>;
  }

  return <section className="prc-roster" style={{ minHeight: '100%' }} aria-label={office + '列表'}>
    <DirectoryCard title={office + '列表'} actions={<span className="prc-roster-count">共 {roster.seats} 席</span>}>
      {error && !pending && <p role="alert">{error}</p>}
      {roster.balanceUnavailable && <p role="status">部分账户余额暂不可用</p>}
      <div className="prc-roster-grid">
        {Array.from({ length: roster.seats }, (_, index) => index).slice(start, end).map(index => {
          const person = roster.assignments[index];
          const name = person ? (person.familyName + person.givenName).trim() || '未填写' : '暂无任职';
          return <article className="prc-roster-card" key={index} aria-label={'第 ' + (index + 1) + ' 席 ' + name}>
            <header className="prc-roster-header">
              <span className="prc-roster-index">{index + 1}</span>
              <span className="prc-roster-person"><strong>{office}</strong><span aria-hidden="true">·</span><strong>{name}</strong></span>
              {person && <div className="prc-roster-action">{person.activated === true
                ? <span>已激活</span>
                : <button type="button" disabled={working || !!pending || !roster.roleActive || !person.effective
                    || !person.accountId || person.activated == null}
                    onClick={() => void begin(person.personCid)}>激活</button>}</div>}
            </header>
            <dl className="prc-roster-fields">
              <div className="prc-roster-pair">
                <div><dt>来源</dt><dd>{person?.assignmentSourceLabel || '暂无'}</dd></div>
                <div><dt>任期</dt><dd>{person ? termLabel(roster.termRequired, person.termStart, person.termEnd) : '暂无'}</dd></div>
              </div>
              <div><dt>账户余额</dt><dd>{person ? (person.balanceFen == null ? '—' : formatBalance(person.balanceFen)) : '暂无'}</dd></div>
              <div><dt>身份CID号</dt><dd>{person ? <IdentityCidText value={person.personCid} /> : '暂无'}</dd></div>
              <div><dt>绑定主账户</dt><dd>{person
                ? person.accountId ? <code>{tryEncodeCc58(person.accountId)}</code> : '无有效绑定'
                : '暂无'}</dd></div>
            </dl>
          </article>;
        })}
      </div>
      <DirectoryPager {...pagination} />
      {pending && <DirectOperationDialogs.Provider value><CitizenSignatureModal open title={'激活 · ' + office} qrValue={pending.requestJson}
        qrHint={seconds ? `请用该任职人员绑定的钱包签名 · ${seconds} 秒` : '签名请求已过期，请重新激活'}
        scannerHint={error ? <span role="alert">{error}</span> : '扫描钱包返回的签名二维码'}
        scannerButtonText="扫描激活签名" scannerLoading={working} scannerDisabled={working || !!error || seconds === 0}
        onDetected={verify} onScannerError={setError}
        onCancel={() => { if (!operation.current) { setPending(undefined); setError(''); } }} /></DirectOperationDialogs.Provider>}
    </DirectoryCard>
  </section>;
}
