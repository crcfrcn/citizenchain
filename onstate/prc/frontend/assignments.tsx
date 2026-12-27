import { DirectoryCard, IdentityCidText, formatBalance, tryEncodeCc58,
  useGovernancePublicRead, type PublicInstitutionRoster } from '@citizenchain/onstate-platform';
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

/** 与节点采用同一席位顺序。空席保留完整卡片，页面仅展示任职资料。 */
export function ReserveAssignments({ base, cid }: { base: string; cid: string }) {
  const result = useGovernancePublicRead<PublicInstitutionRoster>(base, new URLSearchParams({view: 'roster', cid}).toString());
  const roster = result?.data;
  if (!result) return <DirectoryCard title={office + '列表'}><p role="status">正在读取任职名单</p></DirectoryCard>;
  if (result.error || !roster || roster.cid !== cid || roster.roleCode !== roleCode
    || !Number.isSafeInteger(roster.seats) || roster.seats <= 0 || roster.assignments.length > roster.seats) {
    return <DirectoryCard title={office + '列表'}><p role="alert">{result.error || '机构席位数据不可用'}</p></DirectoryCard>;
  }

  return <section className="prc-roster" aria-label={office + '列表'}>
    <DirectoryCard title={office + '列表'} actions={<span className="prc-roster-count">共 {roster.seats} 席</span>}>
      {roster.balanceUnavailable && <p role="status">部分账户余额暂不可用</p>}
      <div className="prc-roster-grid">
        {Array.from({length: roster.seats}, (_, index) => {
          const person = roster.assignments[index];
          const name = person ? (person.familyName + person.givenName).trim() || '未填写' : '暂无任职';
          return <article className="prc-roster-card" key={index} aria-label={'第 ' + (index + 1) + ' 席 ' + name}>
            <header className="prc-roster-header">
              <span className="prc-roster-index">{index + 1}</span>
              <span className="prc-roster-person"><strong>{office}</strong><span aria-hidden="true">·</span><strong>{name}</strong></span>
            </header>
            <dl className="prc-roster-fields">
              <div className="prc-roster-pair">
                <div><dt>来源</dt><dd>{person?.assignmentSourceLabel || '暂无'}</dd></div>
                <div><dt>任期</dt><dd>{person ? termLabel(roster.termRequired, person.termStart, person.termEnd) : '暂无'}</dd></div>
              </div>
              <div><dt>账户余额</dt><dd>{person ? (person.balanceFen == null ? '—' : formatBalance(person.balanceFen)) : '暂无'}</dd></div>
              <div><dt>身份CID号</dt><dd>{person ? <IdentityCidText value={person.personCid} /> : '暂无'}</dd></div>
              <div><dt>绑定账户</dt><dd>{person
                ? person.accountId ? <code>{tryEncodeCc58(person.accountId)}</code> : '无有效绑定'
                : '暂无'}</dd></div>
            </dl>
          </article>;
        })}
      </div>
    </DirectoryCard>
  </section>;
}
