// 展示公民产品体系及各产品的平台下载入口。 / Display the Citizen product ecosystem and platform-specific download entry points.

import SectionTitle from '../components/SectionTitle'
import GlowCard from '../components/GlowCard'
import DownloadButton, { type DownloadOption } from '../components/DownloadButton'

interface ProductSystem {
  name: string
  subtitle: string
  desc: string
  features: string[]
  tech: string
  color: string
  fullWidth?: boolean
  downloads: DownloadOption[]
}

const systems: ProductSystem[] = [
  {
    name: '公民',
    subtitle: '公民移动客户端',
    desc: '面向全体公民的移动端应用，公民的链上生活入口：身份CID号与投票凭证、治理投票与选举立法参与、机构与个人多签账户管理、公民广场与加密聊天。',
    features: [
      '身份CID号与投票凭证',
      '治理提案与链上投票',
      '选举与立法参与',
      '机构与个人多签管理',
      '公民币转账交易',
      '公民广场图文动态',
      '加密即时聊天',
      '内置轻节点 (Smoldot)',
    ],
    tech: 'Dart / Flutter / iOS / Android',
    color: 'gold',
    downloads: [
      { label: 'iOS', kind: 'store' },
      { label: 'Android', kind: 'store' },
    ],
  },
  {
    name: '公民钱包',
    subtitle: '离线签名冷钱包',
    desc: '完全离线运行的签名钱包，用于关键身份与治理操作的气隙式 Sr25519 签名，与 CitizenApp 热钱包形成"冷热分离"的双钱包体系。',
    features: [
      '完全离线运行（气隙）',
      'Sr25519 离线签名',
      'QR_V1 统一扫码协议',
      '加密 keystore 私钥保管',
      '交易离线签名',
      '管理员激活签名',
      '治理提案离线签名',
      '登录签名请求/响应',
    ],
    tech: 'Dart / Flutter / 完全离线 / 独立应用',
    color: 'gold',
    fullWidth: false,
    downloads: [
      { label: 'iOS', kind: 'store' },
      { label: 'Android', kind: 'store' },
    ],
  },
  {
    name: '公民链',
    subtitle: 'CitizenChain · runtime / 运行时协议、node / 节点程序、onstate / 链上中国、onapp / 链上应用',
    desc: '公民链软件由运行时协议、节点程序、链上中国和链上应用组成。runtime 执行身份、投票、发行及其他链上规则；node 提供出块、最终性和节点运维；onstate 承接登记、立法及机构治理；onapp 提供个人公民付、私权机构工作台和途遇经营模块。',
    features: [
      'runtime · PoW + GRANDPA 共识',
      'runtime · 四类投票引擎',
      'runtime · 身份 / 发行 / 立法模块',
      'node · 全节点 + 矿工桌面端',
      'node · 可视化节点运维',
      'onstate · 机构统一控制台',
      'onstate · 身份CID号颁发与档案管理',
      'onstate · 立法与表决操作台',
      'onapp · 个人公民付与机构经营',
    ],
    tech: 'Rust / polkadot-sdk / Tauri / Axum / PostgreSQL',
    color: 'blue',
    fullWidth: true,
    // 公民链节点逐平台读取 GitHub 公开正式 Release；安装包直接由 GitHub 交付。 / Read public production GitHub Releases per platform for CitizenChain nodes; GitHub delivers packages directly.
    downloads: [
      { label: 'macOS', kind: 'github-release', platform: 'macos' },
      { label: 'Windows', kind: 'github-release', platform: 'windows' },
      { label: 'LinuxARM', kind: 'github-release', platform: 'linux-arm' },
      { label: 'LinuxAMD', kind: 'github-release', platform: 'linux-amd' },
    ],
  },
]

const workflow = [
  {
    step: '01',
    title: '公民上链',
    desc: '注册局创建公民档案和电子护照 → 公民钱包签名确认 → identity 登记投票或参选所需身份字段',
  },
  {
    step: '02',
    title: '机构注册',
    desc: '链上中国锁定机构类型和管理员集合 → 注册局提交交易 → 公权、教育、私权机构上链生效',
  },
  {
    step: '03',
    title: '立法选举',
    desc: '法律文库组织资料 → 立法入口生成待签交易 → 投票引擎读取公民快照并推进表决或选举',
  },
]

export default function Ecosystem() {
  return (
    <>
      {/* 首屏主视觉 / Hero */}
      <section className="relative overflow-hidden py-24 md:py-32">
        <div className="pointer-events-none absolute inset-0">
          <div className="absolute left-1/2 top-0 h-[500px] w-[700px] -translate-x-1/2 rounded-full bg-gradient-to-b from-gold-500/6 to-transparent blur-3xl" />
        </div>
        <div className="relative mx-auto max-w-7xl px-6">
          <SectionTitle
            subtitle="产品体系"
            title="完整的公民链生态"
            description="从链上中国到移动钱包，从法律文库到投票引擎，公民链把注册、立法、选举、机构和资产操作连成完整闭环。"
          />
        </div>
      </section>

      <div className="mx-auto h-px max-w-7xl bg-gradient-to-r from-transparent via-gold-500/30 to-transparent" />

      {/* 系统组成 / Systems */}
      <section className="mx-auto max-w-7xl px-6 py-24">
        <SectionTitle subtitle="核心产品" title="三大核心系统" />
        <div className="grid gap-8 md:grid-cols-2">
          {systems.map((s) => (
            <GlowCard
              key={s.name}
              glow={s.color === 'gold' ? 'gold' : 'blue'}
              className={`flex flex-col ${s.fullWidth ? 'md:col-span-2' : ''}`}
            >
              <div className="mb-3 flex items-start justify-between gap-4">
                <div className="min-w-0">
                  <div className="mb-1 text-xs font-medium uppercase tracking-wider text-gold-400">{s.subtitle}</div>
                  <h3 className="text-2xl font-bold text-white">{s.name}</h3>
                </div>
                <DownloadButton productLabel={s.name} options={s.downloads} />
              </div>
              <p className="mb-6 text-sm leading-relaxed text-slate-400">{s.desc}</p>

              <div className={`mb-6 grid gap-2 grid-cols-2 ${s.fullWidth ? 'md:grid-cols-4' : ''}`}>
                {s.features.map((f) => (
                  <div key={f} className="flex items-center gap-2 text-sm text-slate-300">
                    <span className="h-1 w-1 rounded-full bg-gold-400" />
                    {f}
                  </div>
                ))}
              </div>

              <div className="mt-auto border-t border-white/10 pt-4">
                <span className="text-xs font-medium text-slate-500">技术栈：</span>
                <span className="ml-1 text-xs font-mono text-slate-400">{s.tech}</span>
              </div>
            </GlowCard>
          ))}
        </div>
      </section>

      <div className="mx-auto h-px max-w-7xl bg-gradient-to-r from-transparent via-white/10 to-transparent" />

      {/* 跨产品工作流 / Cross-product workflow */}
      <section className="mx-auto max-w-7xl px-6 py-24">
        <SectionTitle
          subtitle="协作流程"
          title="跨产品协作工作流"
          description="各系统之间通过扫码签名、链上身份和投票引擎实现可信协作。"
        />
        <div className="grid gap-8 md:grid-cols-3">
          {workflow.map((w) => (
            <GlowCard key={w.step} glow="gold">
              <div className="mb-4 inline-flex h-12 w-12 items-center justify-center rounded-xl bg-gradient-to-br from-gold-400/20 to-gold-600/20 text-lg font-bold text-gold-400">
                {w.step}
              </div>
              <h3 className="mb-3 text-lg font-semibold text-white">{w.title}</h3>
              <p className="text-sm leading-relaxed text-slate-400">{w.desc}</p>
            </GlowCard>
          ))}
        </div>
      </section>

      {/* 安全 / Security */}
      <section className="border-t border-white/10 bg-gradient-to-b from-navy-900/40 to-navy-950 py-24">
        <div className="mx-auto max-w-5xl px-6">
          <SectionTitle subtitle="安全保障" title="端到端密码学安全" />
          <div className="grid gap-6 md:grid-cols-2 lg:grid-cols-4">
            <GlowCard glow="blue" className="text-center">
              <div className="mb-3 text-3xl font-bold text-gold-400">Sr25519</div>
              <h3 className="mb-2 text-base font-semibold text-white">数字签名</h3>
              <p className="text-sm text-slate-400">Schnorr 签名方案，提供高效安全的身份认证与交易签名</p>
            </GlowCard>
            <GlowCard glow="blue" className="text-center">
              <div className="mb-3 text-3xl font-bold text-gold-400">Blake2</div>
              <h3 className="mb-2 text-base font-semibold text-white">哈希算法</h3>
              <p className="text-sm text-slate-400">高性能密码学哈希，用于区块哈希、默克尔树与数据完整性验证</p>
            </GlowCard>
            <GlowCard glow="blue" className="text-center">
              <div className="mb-3 text-3xl font-bold text-gold-400">AES-256</div>
              <h3 className="mb-2 text-base font-semibold text-white">数据加密</h3>
              <p className="text-sm text-slate-400">AES-256-GCM 加密保护密钥库静态数据，HKDF 密钥派生确保安全</p>
            </GlowCard>
            <GlowCard glow="blue" className="text-center">
              <div className="mb-3 text-3xl font-bold text-gold-400">ML-DSA-65</div>
              <h3 className="mb-2 text-base font-semibold text-white">抗量子升级（PQC）</h3>
              <p className="text-sm text-slate-400">NIST 后量子签名与 ML-KEM-768 密钥封装，升级路线已定稿，不换助记词与地址在位切换</p>
            </GlowCard>
          </div>
        </div>
      </section>
    </>
  )
}
