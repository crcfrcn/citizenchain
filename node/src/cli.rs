//! 定义节点命令行参数、子命令及归档模式选项。 / Define node command line parameters, subcommands and archive mode options.

#[derive(Debug, clap::Parser)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub subcommand: Option<Subcommand>,

    #[clap(flatten)]
    pub run: sc_cli::RunCmd,

    #[arg(skip)]
    pub(crate) node_key_output: Option<NodeKeyOutput>,

    /// PoW 挖矿线程数。默认使用 CPU 可用并行度。设为 0 禁用挖矿。 / PoW mining thread count. By default, the CPU can be used in parallel. Set to 0 to disable mining.
    #[arg(long, value_name = "COUNT")]
    pub mining_threads: Option<usize>,

    /// GPU 挖矿设备编号（默认 0）。需编译时启用 gpu-mining feature。 / GPU mining device number (default 0). You need to enable gpu-mining feature when compiling.
    #[arg(long, value_name = "INDEX")]
    pub gpu_device: Option<usize>,

    /// 强制禁用 GPU 挖矿，即使编译了 gpu-mining feature。 / Force GPU mining to be disabled, even if the gpu-mining feature is compiled.
    #[arg(long)]
    pub no_gpu: bool,

    /// 把本节点以清算行角色启动，参数为清算行机构 CID。 / Start this node with the role of the clearing line, and the parameter is the clearing line institution CID.
    /// 主账户由 CID 和统一账户派生协议确定，不再作为机构身份参数输入。若不设则节点不启动清算行组件 / The main account is determined by the CID and the unified account derivative agreement, and is no longer entered as an institutional identity parameter. If it is not set, the node will not start the clearing line component.
    /// (RPC / ledger / settlement/listener 全部跳过)。 / (Skip all RPC / ledger / settlement / listener).
    #[arg(long = "clearing-bank-cid-number", value_name = "CID_NUMBER")]
    pub bank_cid: Option<String>,

    /// 清算批次提交岗位码；必须与清算行 CID 和已解锁签名钱包的有效任职一致。 / The liquidation batch submits the job code; it must be consistent with the CID of the clearing bank and the valid position of the unlocked signature wallet.
    #[arg(long = "clearing-bank-role-code", value_name = "ROLE_CODE")]
    pub bank_role: Option<String>,

    /// 解锁 `nodeoffchain::keystore` 里清算行 / Unlock the clearing line in `nodeoffchain::keystore`
    /// 管理员 sr25519 私钥的密码。不提供时签名密钥保持 `None`,节点只保留 / The password of the administrator sr25519 private key. When not provided, the signature key remains `None`, and the node is only kept.
    /// 查询 RPC;扫码提交需要生成 L2 ACK 签名,packer 上链也需要批次签名, / Query RPC; scanning submission needs to generate L2 ACK signature, and packer on-chain also needs batch signatures,
    /// 二者都会 fail-fast,直到密码提供并重启。 / Both will fail-fast until the password is provided and restarted.
    #[arg(long, value_name = "PASSWORD")]
    pub clearing_bank_password: Option<String>,

    /// `nodeoffchain::reserve` 主账对账触发周期(秒)。 / `nodeoffchain::reserve` main account reconciliation trigger cycle (seconds).
    /// 缺省 300(5 分钟)。设为 0 则关闭对账 worker(不推荐,仅用于排障)。 / The default is 300 (5 minutes). If it is set to 0, the reconciliation worker will be closed (not recommended, only for troubleshooting).
    /// 仅在 `--clearing-bank-cid-number` 生效时启用。 / Enable only when `--clearing-bank-cid-number` takes effect.
    #[arg(long = "clearing-reserve-monitor-interval-secs", value_name = "SECS")]
    pub reserve_interval_secs: Option<u64>,
}

#[derive(Debug, clap::Subcommand)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Subcommand {
    /// 在兼容国家链之间自动登记并转发最终性和资产证明。 / Automatically register and forward the finality and asset certificate between the compatible national chains.
    CrosschainRelay {
        /// 公民链HTTPS RPC端点，可重复指定。 / CitizenChain HTTPS RPC endpoint, which can be specified repeatedly.
        #[arg(long = "rpc", required = true, num_args = 1..)]
        rpc: Vec<String>,
        /// 只执行一轮，默认持续轮询并重试。 / Only one round is executed, and the default is continuous polling and retry.
        #[arg(long)]
        once: bool,
        #[arg(long, default_value_t = 5)]
        interval_secs: u64,
    },
    /// 制备、签名、提交跨链用户交易并查询状态。 / Prepare, sign, submit cross-chain user transactions and query the status.
    #[command(subcommand)]
    Crosschain(CrosschainCommand),
    /// 查询和制备上游同钱包兑换；签名与提交继续使用通用交易入口。 / Quote and prepare upstream same-wallet swaps using the common signing and submission flow.
    #[command(subcommand)]
    Exchange(ExchangeCommand),

    /// 密钥管理命令行工具。 / Key management cli utilities
    #[command(subcommand)]
    Key(sc_cli::KeySubcommand),

    /// 导出链规。 / Export the chain specification.
    ExportChainSpec(sc_cli::ExportChainSpecCmd),

    /// 验证区块。 / Validate blocks.
    CheckBlock(sc_cli::CheckBlockCmd),

    /// 导出区块。 / Export blocks.
    ExportBlocks(sc_cli::ExportBlocksCmd),

    /// 把指定区块的状态导出为链规。 / Export the state of a given block into a chain spec.
    ExportState(sc_cli::ExportStateCmd),

    /// 导入区块。 / Import blocks.
    ImportBlocks(sc_cli::ImportBlocksCmd),

    /// 清除整条链的本地数据。 / Remove the whole chain.
    PurgeChain(sc_cli::PurgeChainCmd),

    /// 把链回退到先前状态。 / Revert the chain to a previous state.
    Revert(sc_cli::RevertCmd),

    /// 显式启用runtime-benchmarks后提供完整基准子命令。 / After explicitly enabling runtime-benchmarks, it provides a complete benchmark subcommand.
    #[cfg(feature = "runtime-benchmarks")]
    #[command(subcommand)]
    Benchmark(frame_benchmarking_cli::BenchmarkCmd),

    /// 数据库元数据列信息。 / Db meta columns information.
    ChainInfo(sc_cli::ChainInfoCmd),
}

impl Cli {
    /// 必须先准备P2P路径，再让SDK进行权威节点存在性检查。 / Prepare P2P paths before SDK authority-key checks.
    pub(crate) fn prepare_run_paths(&mut self) -> Result<std::path::PathBuf, String> {
        use sc_cli::SubstrateCli;
        let base = self
            .run
            .shared_params
            .base_path()
            .map_err(|e| e.to_string())?
            .map(|p| p.path().to_path_buf())
            .unwrap_or(nodedesktop::security::default_data_root()?);
        let spec = self.load_spec(
            &self
                .run
                .shared_params
                .chain_id(self.run.shared_params.is_dev()),
        )?;
        let country = private::country_dir(&base, spec.id())?;
        self.run.shared_params.base_path = Some(base);
        let keys = &mut self.run.network_params.node_key_params;
        if keys.node_key.is_none() && keys.node_key_file.is_none() {
            keys.node_key_file = Some(country.join("network/secret_ed25519"));
        }
        if let Some(path) = &keys.node_key_file {
            let directory = private::Directory::open(path.parent().ok_or("network-key parent missing")?, true)?;
            directory.open_file(path.file_name().and_then(|v|v.to_str()).ok_or("invalid network-key filename")?)?;
        }
        Ok(country)
    }

    /// 所有CLI操作共用国家目录布局。 / All CLI operations share the national layout.
    pub(crate) fn chain_runner<T, DVC>(
        &self,
        command: &T,
    ) -> sc_cli::Result<(sc_cli::Runner<Self>, private::LedgerLease)>
    where
        T: sc_cli::CliConfiguration<DVC>,
        DVC: sc_cli::DefaultConfigurationValues,
    {
        use sc_cli::SubstrateCli;
        let mut runner = self.create_runner(command)?;
        if command.shared_params().base_path()?.is_none() {
            runner.config_mut().base_path = sc_service::BasePath::new(
                nodedesktop::security::default_data_root().map_err(sc_cli::Error::Input)?,
            );
        }
        apply_chain_paths(runner.config_mut()).map_err(sc_cli::Error::Input)?;
        let lease =
            private_ledger_lease(&runner.config().data_path).map_err(sc_cli::Error::Input)?;
        Ok((runner, lease))
    }

    /// 桌面和独立CLI使用同一参数合同；上游裁剪参数只允许完整归档值。 / Desktop and independent CLI use the same parameter contract; upstream cropping parameters only allow complete archiving values.
    pub(crate) fn parse_archive_from<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        use clap::{CommandFactory, FromArgMatches};
        use sc_cli::SubstrateCli;
        fn archive_options(mut command: clap::Command) -> clap::Command {
            for id in ["state_pruning", "blocks_pruning"] {
                if command.get_arguments().any(|arg| arg.get_id() == id) {
                    command = command.mut_arg(id, |arg| {
                        arg.default_value("archive")
                            .value_parser(clap::builder::ValueParser::new(|value: &str| {
                                if value == "archive" {
                                    Ok(sc_cli::DatabasePruningMode::Archive)
                                } else {
                                    Err("公民链归档全节点只允许 archive，禁止裁剪状态或区块"
                                        .to_string())
                                }
                            }))
                    });
                }
            }
            command.mut_subcommands(archive_options)
        }
        let command = archive_options(Self::setup_command(Self::command()));
        let matches = command.try_get_matches_from(args)?;
        let mut cli = Self::from_arg_matches(&matches)?;
        if let Some(key) = matches
            .subcommand_matches("key")
            .and_then(|m| m.subcommand_matches("generate-node-key"))
        {
            let file = key.get_one::<std::path::PathBuf>("file").cloned();
            let base = key.get_one::<std::path::PathBuf>("base_path").cloned();
            if file.is_some() || base.is_some() || key.get_flag("default_base_path") {
                let path = if let Some(file) = file {
                    file
                } else {
                    let root = base.unwrap_or(
                        nodedesktop::security::default_data_root()
                            .map_err(|e| clap::Error::raw(clap::error::ErrorKind::Io, e))?,
                    );
                    let spec = cli
                        .load_spec(
                            key.get_one::<String>("chain")
                                .map(String::as_str)
                                .unwrap_or(""),
                        )
                        .map_err(|e| clap::Error::raw(clap::error::ErrorKind::InvalidValue, e))?;
                    private::country_dir(&root, spec.id())
                        .map_err(|e| clap::Error::raw(clap::error::ErrorKind::InvalidValue, e))?
                        .join("network/secret_ed25519")
                };
                cli.node_key_output = Some(NodeKeyOutput {
                    path,
                    binary: key.get_flag("bin"),
                });
            }
        }
        Ok(cli)
    }
}

#[derive(Debug)]
pub(crate) struct NodeKeyOutput {
    pub path: std::path::PathBuf,
    pub binary: bool,
}

pub(crate) fn generate_node_key(output: &NodeKeyOutput) -> Result<(), String> {
    use std::io::Write;
    let absolute = std::path::absolute(&output.path).map_err(|e| e.to_string())?;
    let directory = private::Directory::open(absolute.parent().ok_or("key parent missing")?, true)?;
    // 生成和PeerID算法完全复用SDK；只适配安全的新建路径。 / SDK generation and Peer ID; adapt only exclusive private output.
    let pair = sc_network::config::NodeKeyConfig::Ed25519(sc_network::config::Secret::New)
        .into_keypair()
        .map_err(|e| e.to_string())?;
    let secret = pair.secret();
    let bytes = if output.binary {
        secret.as_ref().to_vec()
    } else {
        hex::encode(secret.as_ref()).into_bytes()
    };
    let name = absolute
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("invalid key filename")?;
    let mut file = directory.create_file(name, true)?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    eprintln!(
        "{}",
        nodecontrol::bootnodes::peer_id_from_node_key_hex(&hex::encode(secret.as_ref()))?
    );
    Ok(())
}

/// 国家链统一用户交易入口；签名复用已有算法，不维护另一套钱包。 / The national chain unifies the user transaction entrance; the signature reuses the existing algorithm and does not maintain another set of wallets.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum CrosschainCommand {
    /// 查询链上参数并制备可审阅的用户签名请求。 / Query the parameters on the chain and prepare a user signature request that can be reviewed.
    Prepare {
        #[arg(long)]
        rpc: String,
        #[arg(long)]
        account: sp_core::H256,
        #[arg(long)]
        destination: Option<sp_core::H256>,
        #[arg(long)]
        asset_origin: Option<sp_core::H256>,
        #[arg(long)]
        recipient: sp_core::H256,
        #[arg(long)]
        amount: u128,
        #[arg(long)]
        expires_at: Option<u64>,
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// 离线读取指定的既有密钥文件并签名，不联网。 / Read and sign the specified existing key file offline without connecting to the Internet.
    Sign {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        key_file: std::path::PathBuf,
        #[arg(long, value_parser=["sr25519","mldsa65"])]
        scheme: String,
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// 离线校验签名并组装完整交易hex。 / Offline proofread the signature verification name and assemble the complete transaction hex.
    Assemble {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        signature: std::path::PathBuf,
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// 预执行、提交并等待发送执行的最终确认。 / Pre-execute, submit and wait for the final confirmation of the execution.
    Submit {
        #[arg(long)]
        rpc: String,
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        signature: std::path::PathBuf,
    },
    /// 查询消息及内部转发状态，可按原发送块查询结算记录。 / To query the message and internal forwarding status, you can query the settlement record according to the original sending block.
    Status {
        #[arg(long, required=true, num_args=1..)]
        rpc: Vec<String>,
        #[arg(long)]
        source: sp_core::H256,
        #[arg(long)]
        nonce: u64,
        #[arg(long)]
        from_block: Option<u32>,
    },
}
impl CrosschainCommand {
    pub(crate) fn run(&self) -> Result<(), String> {
        use exchange::transaction as tx;
        let read =
            |path: &std::path::Path| std::fs::read_to_string(path).map_err(|e| e.to_string());
        let request = |path: &std::path::Path| -> Result<tx::Prepared, String> {
            serde_json::from_str(&read(path)?).map_err(|e| e.to_string())
        };
        let write = |path: &std::path::Path, text: String| -> Result<(), String> {
            use std::io::Write;
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            options
                .open(path)
                .and_then(|mut f| f.write_all(text.as_bytes()))
                .map_err(|e| e.to_string())
        };
        match self {
            Self::Prepare {
                rpc,
                account,
                destination,
                asset_origin,
                recipient,
                amount,
                expires_at,
                output,
            } => {
                let r = exchange::transfer::prepare(
                    rpc,
                    *account,
                    *destination,
                    *asset_origin,
                    *recipient,
                    *amount,
                    *expires_at,
                )?;
                write(
                    output,
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?,
                )
            }
            Self::Sign {
                request: path,
                key_file,
                scheme,
                output,
            } => write(output, tx::sign(&request(path)?, scheme, key_file)?),
            Self::Assemble {
                request: path,
                signature,
                output,
            } => write(output, tx::assemble(&request(path)?, &read(signature)?)?),
            Self::Submit {
                rpc,
                request: path,
                signature,
            } => {
                println!(
                    "{}",
                    tx::submit_signed(rpc, &request(path)?, &read(signature)?)?
                );
                Ok(())
            }
            Self::Status {
                rpc,
                source,
                nonce,
                from_block,
            } => {
                println!("{}", exchange::transfer::status_from(rpc, *source, *nonce, *from_block)?);
                Ok(())
            }
        }
    }
}

/// 复用SDK数据库和密钥类型，只统一路径；调用一次。 / Reuse SDK storage types and normalize paths once.
pub(crate) fn apply_chain_paths(config: &mut sc_service::Configuration) -> Result<(), String> {
    use sc_service::config::{DatabaseSource, KeystoreConfig};
    let old = config.data_path.clone();
    let country =
        nodedesktop::security::chain_data_dir(config.base_path.path(), config.chain_spec.id())?;
    private::Directory::open(&country, true)?;
    let full = country.join("full");
    config.database = match &config.database {
        DatabaseSource::Auto { cache_size, .. } => DatabaseSource::Auto {
            paritydb_path: full.clone(),
            rocksdb_path: full,
            cache_size: *cache_size,
        },
        DatabaseSource::RocksDb { cache_size, .. } => DatabaseSource::RocksDb {
            path: full,
            cache_size: *cache_size,
        },
        DatabaseSource::ParityDb { .. } => DatabaseSource::ParityDb { path: full },
        DatabaseSource::Custom { .. } => {
            return Err("custom database has no national directory".into())
        }
    };
    if let KeystoreConfig::Path { path, .. } = &mut config.keystore {
        if *path == old.join("keystore") {
            *path = country.join("keystore");
        }
    }
    if let sc_network::config::NodeKeyConfig::Ed25519(sc_network::config::Secret::File(path)) =
        &mut config.network.node_key
    {
        if *path == old.join("network/secret_ed25519") {
            *path = country.join("network/secret_ed25519");
        }
    }
    config.network.net_config_path = Some(country.join("network"));
    config.data_path = country.clone();
    config.base_path = sc_service::BasePath::new(country);
    Ok(())
}

pub(crate) fn private_ledger_lease(
    country: &std::path::Path,
) -> Result<private::LedgerLease, String> {
    private::LedgerLease::acquire(country)
}

/// 金额和限额均为对应资产最小单位。 / Amounts and limits use the corresponding asset's smallest units.
#[derive(Debug,clap::Subcommand)]
pub(crate) enum ExchangeCommand {
    Quote {
        #[arg(long)] rpc:String,
        #[arg(long)] asset_in:Option<u32>,
        #[arg(long)] asset_out:Option<u32>,
        #[arg(long)] amount:u128,
        #[arg(long)] exact_output:bool,
    },
    Prepare {
        #[arg(long)] rpc:String,
        #[arg(long)] account:sp_core::H256,
        #[arg(long)] asset_in:Option<u32>,
        #[arg(long)] asset_out:Option<u32>,
        #[arg(long)] amount:u128,
        #[arg(long)] limit:u128,
        #[arg(long)] exact_output:bool,
        #[arg(long)] output:std::path::PathBuf,
    },
}
impl ExchangeCommand {
    pub(crate) fn run(&self)->Result<(),String>{
        match self {
            Self::Quote{rpc,asset_in,asset_out,amount,exact_output}=>println!("{}",serde_json::to_string_pretty(&exchange::exchange::quote(rpc,*asset_in,*asset_out,*amount,*exact_output)?).map_err(|e|e.to_string())?),
            Self::Prepare{rpc,account,asset_in,asset_out,amount,limit,exact_output,output}=>{
                use std::io::Write;
                let request=exchange::exchange::prepare(rpc,*account,*asset_in,*asset_out,*amount,*limit,*exact_output)?;
                let mut options=std::fs::OpenOptions::new();options.create_new(true).write(true);
                #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
                options.open(output).and_then(|mut f|f.write_all(serde_json::to_string_pretty(&request).map_err(std::io::Error::other)?.as_bytes())).map_err(|e|e.to_string())?;
            },
        }
        Ok(())
    }
}
