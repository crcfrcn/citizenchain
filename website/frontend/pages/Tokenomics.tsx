// 展示公民币发行、分配、手续费及经济模型。 / Display Citizen coin issuance, allocation, transaction fees, and economic model.

import SectionTitle from '../components/SectionTitle'
import GlowCard from '../components/GlowCard'

const allocations = [
  {
    name: '创世发行',
    amount: '1,443.50 亿',
    percent: 6.47,
    desc: '创世金额分配给六个指定账户及 19 名创世委员，余额写入国家储委会主账户',
    color: 'bg-gold-400',
  },
  {
    name: '省储行创立发行',
    amount: '1,443.50 亿',
    percent: 6.47,
    desc: '永久质押省储行创立发行的公民币，不进入流通',
    color: 'bg-gold-600',
  },
  {
    name: '省储行利息发行',
    amount: '728.97 亿',
    percent: 3.27,
    desc: '按质押基数逐年结算利息，年利率线性递减，100 年后停止',
    color: 'bg-navy-400',
  },
  {
    name: '全节点铸块发行',
    amount: '999.90 亿',
    percent: 4.49,
    desc: 'PoW 出块奖励，逐块释放约 1000 万个区块',
    color: 'bg-navy-300',
  },
  {
    name: '公民发行',
    amount: '15,719.82 亿',
    percent: 70.51,
    desc: '公民完成链上身份登记后按规则领取认证奖励',
    color: 'bg-gradient-to-r from-gold-300 to-gold-500',
  },
  {
    name: '两和基金发行',
    amount: '1,958.19 亿',
    percent: 8.78,
    desc: '创世一次性写入国家储委会两和基金账户',
    color: 'bg-navy-500',
  },
]

type Economic = {
  label: string
  value?: string
  units?: { k: string; v: string }[]
}

const economics: Economic[] = [
  { label: '代币符号', value: 'GMB' },
  { label: '代币名称', value: '公民币' },
  {
    label: '货币单位',
    units: [
      { k: '基本单位', v: '元 (Yuan)' },
      { k: '最小单位', v: '分 (Fen)' },
    ],
  },
  { label: '精度', value: '1 元 = 100 分' },
  { label: '固定发行合计', value: '2.23万亿 GMB' },
  { label: '普通本币链上金额交易基础费', value: '0.1%（最低 0.1 元）' },
  { label: '普通链上转账备注费', value: '非空备注每笔加收 1 元' },
  { label: '表决费及机构代付', value: '适用固定表决费的调用由签名者支付 1 元。登记及部分机构治理调用由行权机构的公民付账户代付。' },
  { label: '链下交易费', value: '0.01%–0.1% (最低 0.01 元)' },
  { label: '最小存款', value: '1.11 元' },
]

// 手续费分配 2×2:上排 全节点/清算行,下排 国家储委会公民付账户/安全基金账户。 / Fee distribution, 2 by 2: full nodes/clearing banks above, National Reserve Committee Citizen Pay account/safety-fund account below.
// 链上手续费按 8:1:1(全节点/公民付账户/安全基金),链下清算手续费全部归清算行。 / On-chain fees split 8:1:1 among full nodes, the Citizen Pay account, and the safety fund; off-chain clearing fees belong entirely to clearing banks.
const feeDistribution: { name: string; share: string; desc: string; glow: 'gold' | 'blue'; tx: string }[] = [
  { name: '全节点奖励', share: '80%', desc: '出块全节点获得链上交易手续费的 80%', glow: 'blue', tx: '链上交易' },
  { name: '清算行', share: '100%', desc: '链下清算手续费全部归实际执行清算的清算行节点所有', glow: 'gold', tx: '链下交易' },
  { name: '国家储委会公民付账户', share: '10%', desc: '国家储委会公民付账户用于国家储委会运营', glow: 'blue', tx: '链上交易' },
  { name: '安全基金账户', share: '10%', desc: '网络安全与应急储备基金', glow: 'blue', tx: '链上交易' },
]

export default function Tokenomics() {
  return (
    <>
      {/* 基本信息 / Basic Info */}
      <section className="mx-auto max-w-7xl px-6 py-24">
        <SectionTitle subtitle="基本参数" title="公民币核心指标" />
        <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
          {economics.map((e) => (
            <div key={e.label} className="rounded-xl border border-white/[0.08] bg-white/[0.03] p-5">
              <div className="text-xs font-medium uppercase tracking-wider text-gold-400">{e.label}</div>
              {e.units ? (
                <div className="mt-2 space-y-1.5">
                  {e.units.map((u) => (
                    <div key={u.k} className="flex items-baseline justify-between gap-2">
                      <span className="text-xs text-slate-400">{u.k}</span>
                      <span className="text-sm font-semibold text-white">{u.v}</span>
                    </div>
                  ))}
                </div>
              ) : (
                <div className="mt-2 text-sm font-semibold text-white">{e.value}</div>
              )}
            </div>
          ))}
        </div>
      </section>

      <div className="mx-auto h-px max-w-7xl bg-gradient-to-r from-transparent via-white/10 to-transparent" />

      {/* 代币分配 / Token Allocation */}
      <section className="mx-auto max-w-7xl px-6 py-24">
        <SectionTitle
          subtitle="代币分配"
          title="发行分配方案"
          description="基于《公民宪法》发行的法定数字货币，通过多渠道发行机制确保公平分配。"
        />

        <div className="grid gap-6 md:grid-cols-2">
          {allocations.map((a) => (
            <GlowCard key={a.name} glow="gold">
              <div className="mb-4 flex items-center justify-between">
                <h3 className="text-lg font-semibold text-white">{a.name}</h3>
                <span className="text-2xl font-bold text-gold-400">{a.percent}%</span>
              </div>
              <div className="mb-4 h-2 overflow-hidden rounded-full bg-white/10">
                <div className={`h-full rounded-full ${a.color}`} style={{ width: `${a.percent}%` }} />
              </div>
              <div className="flex items-center justify-between">
                <span className="text-sm text-slate-400">{a.desc}</span>
                <span className="text-sm font-semibold text-white">{a.amount}</span>
              </div>
            </GlowCard>
          ))}
        </div>

      </section>

      <div className="mx-auto h-px max-w-7xl bg-gradient-to-r from-transparent via-white/10 to-transparent" />

      {/* 手续费分配 / Fee Distribution */}
      <section className="mx-auto max-w-7xl px-6 py-24">
        <SectionTitle
          subtitle="手续费分配"
          title="交易费用分配机制"
          description="链上交易手续费按 8:1:1 分配，激励全节点运营同时保障网络安全；链下清算手续费全部归执行清算的清算行。"
        />

        <div className="grid gap-6 md:grid-cols-2">
          {feeDistribution.map((f) => (
            <GlowCard key={f.name} glow={f.glow} className="text-center">
              <div className="mb-2 text-left text-xs font-medium text-gold-400">{f.tx}</div>
              <div className="mb-3 text-4xl font-extrabold text-gold-400">{f.share}</div>
              <h3 className="mb-2 text-lg font-semibold text-white">{f.name}</h3>
              <p className="text-sm text-slate-400">{f.desc}</p>
            </GlowCard>
          ))}
        </div>
      </section>
    </>
  )
}
