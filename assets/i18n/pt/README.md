<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Idioma"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt"><strong>Português ✓</strong></a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="Logotipo CitizenChain">
</p>

# CitizenChain

Os cidadãos **participam da governança, as regras são implementadas por protocolos e a interoperabilidade verificável de ativos é alcançada entre cadeias nacionais independentes.**

CitizenChain é um projeto blockchain soberano de código aberto para cidadania, moeda digital e governança pública. Ele grava identidades pessoais e institucionais, permissões de trabalho, votação de propostas, emissão de ativos e regras de transação no protocolo on-chain e fornece entradas reais de processamento por meio de nós e bancada institucional.

Com base no conceito de “os cidadãos constroem o país e os cidadãos governam o país”, o livro branco da Cadeia da China propõe o objectivo de construir uma República Federal livre e democrática da Nação Chinesa. Os países podem bifurcar, manter e publicar de forma independente seu próprio CitizenChain, definir áreas administrativas, instituições, regras de votação, moeda e taxas de acordo com seus próprios sistemas nacionais e conectar outras cadeias nacionais por meio de protocolos compatíveis.

[Comece](#start) · [Implantar nós](#deploy) · [Crie seu próprio país CitizenChain](#national) · [Arquitetura técnica](#architecture) · [Navegação de documentos](#docs)

> Este README apresenta os recursos de código-fonte do warehouse atual. Os serviços reais disponíveis dependem do pacote de instalação, execução do Runtime, suporte à versão da carteira e status de ativação na cadeia. O lançamento do software do nó e a atualização dos protocolos on-chain são realizados separadamente.

![OnState cuida dos negócios por meio de nós, os nós cuidam da rede e da verificação, e os tempos de execução executam regras on-chain; O aplicativo móvel suportável, a carteira fria e o SDK são cada um independentes](architecture.svg)

## Comece com seu propósito

| o que você quer fazer | por onde começar |
|---|---|
| Use sua carteira, transfira, verifique ativos e negocie | [Baixe o nó de instalação e comece](#start); para o terminal móvel, consulte também [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Participe da sincronização da rede, salvando histórico ou mineração | [Execute um nó](#deploy) |
| Lidar com registro, organização, cargo ou proposta comercial | [Entra OnState](#onstate) |
| Emissão e implantação do CitizenChain do país | [Processo nacional de implantação em cadeia](#national) |
| Compreender a filosofia, o sistema monetário e as regras de governação | [Leia o white paper](../../../CitizenChainWhitepaper.md) |
| Desenvolva nós, módulos on-chain ou negócios institucionais | [Visualizar arquitetura e divisão de código-fonte](#architecture) |

## O que CitizenChain deseja alcançar?

| alvo | Como conseguir |
|---|---|
| Dê aos cidadãos uma identidade verificável na rede | Use o CID para identificar pessoas e instituições e manter a relação vinculativa entre qualificações de identidade e contas de assinatura. |
| Deixe que as decisões públicas sejam executadas de acordo com regras abertas | O mecanismo de votação compartilhada lida com propostas, qualificações, instantâneos da população, contagem de votos e avanço de estágio, e o módulo de negócios executa assuntos após aprovação |
| Deixe a organização ter limites de autorização claros | Determine a autoridade com base na instituição, cargo, posição válida e conta de assinatura corrente, e gerencie múltiplas assinaturas de instituições públicas, instituições privadas e indivíduos, respectivamente. |
| Tornar verificáveis as operações de emissão e financiamento de moeda | O tempo de execução executa regras de emissão, destruição, taxas, reservas e transferência, e os usuários consultam os resultados na cadeia |
| Manter a independência de cada país e alcançar a interoperabilidade de ativos | Cada país possui livros contábeis independentes e governança independente, e as mensagens de ativos entre cadeias são verificadas por meio do registro CC58, certificação de finalidade e certificação de status. |
| Proteja as informações de identidade e as chaves privadas da conta | O departamento de registro mantém arquivos completos de nomes reais e registra o status de identidade necessário na cadeia; a chave privada é gerenciada pelo dispositivo de assinatura correspondente |

A moeda local da China Chain é **GMB**, que atualmente é exibida em yuans e calculada em fen (1/100 de yuan). Caminhos como criação, cidadão, nó completo, banco de reserva provincial e emissão de resolução são regidos pelo acordo respectivamente; o sistema, detalhes de emissão e limites de governança podem ser encontrados no white paper [Livro branco](../../../CitizenChainWhitepaper.md). Outras cadeias nacionais definem as suas próprias moedas e sistemas de acordo com as suas próprias regras nacionais.

Os mecanismos de emissão nativa de cada CitizenChain nacional emitem apenas a sua própria moeda nativa, sem emissão de tokens definidos pelos utilizadores. As representações de moedas estrangeiras e as participações LP continuam como registos do protocolo. A emissão em cadeias externas e as restrições à emissão de tokens por contratos serão concebidas separadamente.

<a id="start"></a>

## Comece: baixe, sincronize, selecione empresa

### 1. Instale o pacote de nós que corresponde ao seu dispositivo

Abra a página de lançamento oficial [Página oficial de lançamento](https://github.com/crcfrcn/citizenchain/releases) e selecione o anexo de acordo com o nome da plataforma e arquitetura da CPU. O pacote de instalação do nó inclui o programa do nó, o terminal de desktop e os componentes de suporte exigidos pelo OnState.

| Plataforma | Arquitetura da CPU | Postar anexo |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Execute o instalador do pacote após a descompactação no macOS; execute o instalador no Windows; a instalação do Linux corresponde a `.deb`. O arquivo `.wasm` na versão `WASM` é usado para entrega em tempo de execução na cadeia. Para uso diário, selecione o pacote de instalação do nó na tabela acima.

### 2. Inicie o nó e aguarde a sincronização

Abra CitizenChain e confirme a inicialização na página inicial **→ Iniciar nó**. Verifique o status da conexão, altura do bloco e altura de confirmação final e aguarde a sincronização do nó.

O logotipo do país na parte superior reflete a corrente real em execução; o menu de idiomas no canto superior direito é usado para alterar o idioma da interface. O software, os regulamentos da cadeia e as informações sobre a moeda local da China Chain correspondem à rede CN.

### 3. Selecione uma conta e cuide dos negócios

| portal de desktop | Principais operações |
|---|---|
| **Home** | Selecione a carteira de transação, visualize o endereço e o saldo e envie transferências em moeda local nesta rede |
| **Transação entre cadeias** | Selecione a cadeia de recebimento para lidar com a transferência de ativos ou com a mesma troca de carteira na cadeia de retenção atual. |
| Registro de transação **** | Verifique o status de confirmação e os resultados da execução após o envio |
| Mineração **** | Verifique o status da mineração e o poder de computação do nó e configure o método de participação conforme necessário |
| **Comitê de Reserva Nacional/Comitê de Reserva Provincial/Banco de Reserva Provincial** | Pessoal autorizado cuida dos serviços de governança organizacional correspondentes |
| **OnState** | Inicie e abra a plataforma institucional de negócios |
| **Conjunto** | Visualize configurações relacionadas ao modo de nó, chave, conta de recompensa e autenticação de dispositivo |
| Livro Branco **/ Constituição Civil** | Leia a filosofia do projeto e as regras públicas |

A conta fria pode adicionar o endereço no gerenciamento de carteira e **CitizenWallet (CitizenWallet)** verifica a solicitação de assinatura, analisa-a offline e retorna a assinatura; a entrada de assinatura quente é autorizada de acordo com o processo de certificação do dispositivo existente. Os métodos de criação, importação e assinatura de conta estão sujeitos às funções suportadas pela carteira utilizada e ao estágio de assinatura na rede.

**A criação de uma carteira e a obtenção da cidadania são tratadas separadamente.** O registro do cidadão é realizado através de uma agência de registro autorizada; as qualificações de voto também devem atender a regras como validade de identidade, vinculação de conta, escopo de votação e instantâneos de propostas.

### 4. Revise, assine e visualize o resultado final

Ao lidar com fundos ou negócios de gestão, verifique a cadeia, conta, beneficiário, valor, taxa e ação específica e siga as instruções para concluir a assinatura. Após o envio, verifique o resultado no registro da transação ou na página da proposta; “Enviado” significa que a transação foi enviada e a efetiva eficácia está sujeita à execução na rede e à confirmação final.

<a id="onstate"></a>

### Equipe institucional: Insira OnState

No nó **OnState → inicie OnState**, clique na entrada da página para abrir o ambiente de trabalho no navegador do sistema. Ao conectar-se pela primeira vez, siga as instruções da interface para concluir as configurações de conexão confiável, use sua carteira para escanear o código QR para fazer login e, em seguida, selecione a organização e o cargo para o qual você tem uma posição válida.

| módulo | Objetivo principal |
|---|---|
| Registro | Registro de cidadão, passaporte eletrônico, registro de organização, nomeação de emprego e pessoal, etc. |
| Yuan Legislativo | Biblioteca jurídica, propostas legislativas, votação representativa e resultados da etapa |
| Yuan Judicial | Organização, cargo, pessoal e bancada de contas, bem como entradas comerciais abertas conforme permissões |
| Instituições privadas | Informações, cargos, contas e serviços exclusivos acessados desta organização |

A plataforma abre funções de acordo com a autorização na rede. O arquivo completo do nome real é armazenado localmente no registro, e assuntos que envolvem alterações na cadeia são assinados pela carteira e verificados pelo Runtime. Para obter detalhes, consulte [OnState explicação](../../../CitizenChainOnState.md).

## Transferência entre cadeias e troca na mesma carteira

![Cada país mantém CitizenChain independentes, usando o CC58 para localizar o par e conectar-se por meio de mensagens e provas; Transferências e trocas são realizadas separadamente](national-networks.svg)

| | Transferência entre cadeias | "Troca entre cadeias" na interface |
|---|---|---|
| o que você quer fazer | Transferir um ativo para uma conta receptora em outra rede | Troque uma moeda que você possui por outra moeda |
| Exemplo | 100 GMB de rede chinesa → carteira de pagamento de outra rede de país | Eu uso o GMB na cadeia atual para trocar por ativos em dólares americanos que foram aceitos na cadeia. |
| Ativos recebidos | Mantenha a identidade do ativo emitido original, 100 GMB ainda é GMB | Obtenha moedas diferentes, o valor é determinado pela cotação e limite de assinatura no pool |
| Local de execução | Cadeia inicial, cadeia receptora, através da cadeia de emissão de ativos quando necessário | O pool de fundos AMM da cadeia de holding atual, retornado para a mesma conta de assinatura |
| Premissa | Protocolos compatíveis, registro completo, RPCs disponíveis, certificados de finalidade e status | Ativos aceitos, pools de fundos, liquidez, saldos e limites de quantidade efetivos |

Após selecionar a cadeia de recebimento na página para transferência entre cadeias, o nó prepara automaticamente o registro necessário de acordo com o RPC**da cadeia em**CC58. Após o usuário concluir a assinatura da transação, o nó continua entregando o certificado, confirmando a chegada e liquidando a conta; ingressar na cadeia de emissão apenas quando for necessária a participação na cadeia de emissão. Os usuários concluem a operação por meio da interface de assinatura e consulta existente sem executar programas de retransmissão adicionais.

Para transferências rejeitadas ou não recebidas no vencimento, o principal será reembolsado conforme comprovante on-chain verificado pelo protocolo; a taxa de entrega cobrada após a transmissão bem-sucedida será retida de acordo com as regras originais. Quando a rede é interrompida ou a cadeia de destino interrompe a confirmação final, a tarefa ainda precisa aguardar dados verificáveis ​​e o tempo local não pode substituir o certificado de reembolso. Mantenha o nó em execução para continuar o processamento e, após reiniciar, as tarefas assinadas serão restauradas do log persistente local.

Para trocar, utilize o pool de capital e a cotação da cadeia de holding atual, sendo necessário confirmar o valor mínimo recebido ou o valor máximo gasto. A precisão da moeda e as taxas são lidas de acordo com a cadeia e ativo correspondente, e a taxa de câmbio muda com a reserva.

<a id="deploy"></a>

## Execute um nó

Conecte-se à cadeia nacional existente e use o pacote de nós publicado por esta cadeia para ter o mesmo regulamento de cadeia congelada **que**. Para criar uma nova cadeia nacional, primeiro conclua o processo de adaptação e criação nacional ](#national) na próxima seção de [.

### execução na área de trabalho

Baixe o pacote de instalação e inicie o nó na página inicial para entrar no processo de execução local; prepare a conexão RPC TLS local na área de trabalho. A sincronização inicial requer o download e a verificação dos dados da cadeia, e o tempo necessário depende da escala histórica, das condições da rede e do disco.

As configurações oferecem dois modos de nó. A seleção é salva e aplicada na próxima inicialização do nó.

- **Arquivo de nó completo (canon, padrão)**: Mantém todo o histórico canônico e remove as ramificações descartadas.
- **Nó completo podado (pruned)**: Mantém os dados dos últimos 64 blocos finalizados para reduzir o uso de disco.

Serviços de interoperabilidade que fornecem provas completas do estado histórico devem usar nós completos de arquivo.

### Linux / Executar sem interface

Primeiro instale o `.deb` oficial correspondente à arquitetura e prepare a política de cadeia congelada e o certificado RPC TLS da rede. O RPC de linha de comando requer a cadeia de certificados PEM com o caminho absoluto de **e a chave privada PKCS#8 DER**; para preparação de certificado específico, consulte Lista de verificação de implantação [Lista de Verificação de Implantação Capítulo 5](../../../CitizenChainDeployment.md#chapter-5).

Em seguida, inicie um nó de sincronização de arquivo e desligue a mineração de CPU e GPU. Primeiro substitua os três `/absolute/path/...` por seus próprios caminhos de arquivo absolutos e certifique-se de que o diretório de dados possa ser gravado pelo usuário atual:

```sh
export CC_BASE="$HOME/.local/share"
export CC_SPEC="/absolute/path/citizenchain-cn.json"
export CITIZENCHAIN_RPC_TLS_CERTIFICATE="/absolute/path/rpc-cert.pem"
export CITIZENCHAIN_RPC_TLS_PRIVATE_KEY="/absolute/path/rpc-key.der"

CITIZENCHAIN_HEADLESS=1 citizenchain \
  --chain "$CC_SPEC" \
  --base-path "$CC_BASE" \
  --name citizenchain-cn-node-1 \
  --mining-threads 0 \
  --no-gpu \
  --state-pruning archive \
  --blocks-pruning archive \
  --rpc-port 9944 \
  --rpc-methods Safe \
  --listen-addr /ip4/0.0.0.0/tcp/30333/wss
```

O diretório de país para este exemplo é `$CC_BASE/citizenchain-cn/`. `--base-path` aponta para o diretório pai do diretório do país e o ID do país é determinado pela regra da cadeia. Ao executar em segundo plano por um longo período, os parâmetros de inicialização verificados, o ambiente e o usuário em execução são gravados no serviço do sistema, e o gerente de serviço supervisiona a saída e a reinicialização.

| interface | Exemplo padrão | Objetivo |
|---|---|---|
| P2P | `30333`, transmissão WSS | Descoberta de nós, propagação de blocos e transações na rede |
| RPC nativo | `https://127.0.0.1:9944` | Consulta do cliente e envio de transações, usando conexão TLS do nó |
| RPC HTTPS externo | Implantado e registrado pelo país | Fornece recursos necessários de consulta, revisão e envio de transações para cadeias compatíveis |
| OnState | Exibido pela página da plataforma | Portal de negócios institucionais no navegador |

P2P e RPC têm suas utilidades. O back-end de cadeia cruzada localiza o RPC peer de acordo com CC58, que é verificado pela verificação de tempo de execução em ambas as extremidades; o escopo do método, o certificado e a política de acesso do RPC público são configurados de acordo com o documento de implantação.

Verifique após a inicialização**Hash de gênese real, PeerId, status de sincronização e altura de confirmação final**. Participar do PoW pode ajustar o thread de mineração, a conta de recompensa e a configuração de GPU suportada conforme necessário; o nó institucional responsável pela votação final do GRANDPA também deve importar sua chave autorizada e completar o serviço on-chain e a configuração de autoridade. Os nós comuns conectados à rede não obtêm automaticamente qualificações de voto institucional.

<a id="national"></a>

## Crie seu próprio país CitizenChain

Equipes técnicas em cada país bifurcam, desenvolvem, constroem e lançam pacotes de instalação de forma independente. Compartilhe protocolos de interoperabilidade compatíveis, mantendo a criação, contas, livros e sistemas independentes do país.

1. **determina o sistema nacional.** Definir áreas administrativas, tipos de organização, cargos, cargos, autoridades, limites de votação, emissão, destruição e taxas, e preparar o livro branco, constituição e conteúdo da plataforma organizacional do país.
2. **Selecione a identidade nacional e adapte o código.** Selecione informações de registro CC58 por código de país; complete a adaptação nacional de regras de negócios, diretório de organização, plataforma e testes em seu próprio Fork.
3. **gera e congela a criação.** prepara a conta inicial, autoridade, chave pública e saldo do país, gera as regras da cadeia do país, verifica o hash de criação e a raiz do estado e distribui o mesmo `chains/citizenchain-xx.json` para todos os nós.
4. Nó de implantação e plataforma de organização **.** usa diretórios de dados independentes, identidades de rede, portas e certificados para completar sincronização, finalidade, assinatura e aceitação de autoridade institucional.
5. Registro **e interoperabilidade de aceitação.** Registre completamente a cadeia doméstica e RPC no CC58, confirme se o tempo de execução realmente executado em cada cadeia interoperável inclui registro e protocolos compatíveis e verifique as transferências entre cadeias, reembolsos após a expiração e encaminhamento da cadeia de emissão necessária.
6. **é lançado e mantido de forma independente.** salva o código-fonte correspondente, pacote de nós, tempo de execução, especificação de cadeia e registro de aceitação e lida com atualizações subsequentes de acordo com as regras de governança nacional.

O código do país é responsável por selecionar o status do registro; regiões administrativas, instituições, autoridades e sistemas monetários ainda são determinados pela implementação nacional. As atualizações CC58 entram em vigor com a entrega do software e tempo de execução correspondentes; o acesso às cadeias existentes exige a conclusão do acordo e prova de aceitação. O registo em cadeia é um acesso técnico e a identidade oficial e os direitos civis do país são confirmados de acordo com o sistema nacional.

Para obter o caminho de modificação completo, geração de criação, comando de implementação e etapas de aceitação, consulte Lista de implementação [CitizenChain lista de implantação](../../../CitizenChainDeployment.md). A CLI `crosschain-relay` reservada pode ser usada para operação, manutenção e diagnóstico independentes; o caminho de processamento automático das transferências atuais de desktop é mostrado acima.

<a id="architecture"></a>

## Arquitetura técnica e divisão de trabalho do código-fonte

### Os quatro componentes principais deste repositório

| Diretório | Assunto | Responsabilidades e principais tecnologias |
|---|---|---|
| [`node/`](../../../node/) | Nó do programa Nó | Ferrugem, libp2p, RocksDB; Geração de bloco PoW, fiação de finalidade GRANDPA, proteção de constituição e proteção de nó; Área de trabalho Tauri / React |
| [`runtime/`](../../../runtime/) | Tempo de execução Runtime | Baseado em Polkadot SDK/FRAME, usando WASM para implementar regras de identidade, conta, ativo, emissão, instituição, votação, legislação e governança |
| [`onstate/`](../../../onstate/) | OnState Na China | Rust/Axum, PostgreSQL, React; bancada organizacional modular, login, gerenciamento de negócios e gerenciamento de dados locais |
| [`onapp/`](../../../onapp/) | Aplicações on-chain OnApp | Host partilhado, aplicação pessoal, espaço de trabalho para instituições privadas e módulos empresariais Tuyu |

PoW é responsável pela geração dos blocos e GRANDPA é responsável pela confirmação final. As transações de contas nativas adotam regras de assinatura de acordo com o estágio on-chain: sr25519 e ML-DSA-65 são suportados no estágio de gênese e ML-DSA-65 é usado em tempo de execução; carteiras e nós devem corresponder às regras do estágio da cadeia alvo.

O projeto também está conectado a transações compatíveis com Ethereum e RPC. As carteiras, ferramentas de contrato e métodos de chamada relevantes devem verificar os recursos suportados pelo tempo de execução atual.

### Continue a se posicionar e alcançar

```text
citizenchain/
├── node/
│   ├── exchange/               # Transferências entre cadeias, trocas e consulta dos resultados de execução
│   │   ├── transfer/           # Mensagens direcionadas, comprovante de entrega, cobrança e reembolsos
│   │   └── exchange/           # Mesma troca de carteira e cotação da rede atual
│   ├── frontend/               # Interface de área de trabalho do nó
│   ├── guard/                  # Constituição e cadeia de guardas estaduais
│   └── src/                    # Hospedagem de nós, RPC, inicialização e ciclo de vida
├── runtime/
│   ├── genesis/             # Tipo de compartilhamento, dados do país, identidade, taxas e outras regras
│   ├── trade/crosschain/ # Protocolo de transferência e adaptação fina upstream AMM
│   ├── vote/           # Mecanismo de votação compartilhada
│   ├── entity/                 # Instituições públicas e privadas
│   ├── governance/             # Atualize, destrua e verifique o gerenciamento de chaves
│   └── issuance/               # Vários módulos de distribuição
├── onstate/                    # Host de plataforma e módulo de negócios institucionais
├── onapp/                      # Host de aplicações, aplicação pessoal, instituições privadas e módulos Tuyu
├── assets/                     # readme/ ilustrações e icons/ ícones do produto
├── chains/                     # Documentos regulatórios da cadeia de cada país
├── crates/                     # Componentes compartilhados neste warehouse
└── scripts/                    # Construção, entrega em tempo de execução e montagem de recursos da plataforma de organização
```

### produtos de apoio

| Produtos | Posicionamento |
|---|---|
| [CitizenApp · Cidadão](https://github.com/crcfrcn/citizenapp) | Nós leves em rede iOS/Android, carteiras quentes, identidade e interação de votação |
| [Carteira Citizen · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | Gerenciamento, revisão e assinatura de contas off-line iOS/Android |
| [CitizenSDK · Pacote de software Citizen](https://github.com/crcfrcn/citizensdk) | Contas compartilhadas, endereços, assinaturas, clientes leves e recursos de leitura de código QR |
| [Atendimento ao Cidadão · CitizenServe](https://github.com/crcfrcn/citizenserve) | Serviço off-chain independente para terminais móveis |
| [CC58](../../../cc58/) | Nome da cadeia nacional, prefixo de endereço, moeda, precisão, identidade de criação, RPC e outras informações de registro |

### Construir a partir da fonte

Primeiro selecione o código-fonte para enviar e manter o arquivo de bloqueio. A versão da ferramenta e a matriz da plataforma são baseadas em [`scripts/config.mjs`](../../../scripts/config.mjs). Para dependências nativas e etapas formais de compilação, consulte [GitHub Actions](../../../.github/workflows/). A declaração atual usa Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0` e PostgreSQL `19.0`; compilações de desktop também requerem o compilador da plataforma correspondente, dependências nativas Tauri e ferramentas de empacotamento.

A entrada de compilação é:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Selecione um comando por vez que corresponda ao host de construção e à arquitetura de CPU.** Estas são as entradas de construção após a configuração das dependências. Compilações dedicadas não nativas precisam preparar o diretório de distribuição PostgreSQL `CITIZENCHAIN_PG_DIST`, caminho Protoc e outros ambientes de acordo com o fluxo de trabalho correspondente; Assinatura formal do macOS, reconhecimento de firma e liberação em cada plataforma usam configuração de fluxo de trabalho. O produto está localizado em `target/build/<平台>/artifact/`.

O pacote de instalação completo consiste em scripts para montar nós, front-ends, módulos OnState e recursos em execução. Para comandos específicos para desenvolvimento e teste, você pode continuar visualizando [Descrição do nó](../../../CitizenChainNode.md), [Descrição do tempo de execução](../../../CitizenChainRuntime.md) e o fluxo de trabalho correspondente.

<a id="docs"></a>

## Navegação de documentos

| Documentação | Leia o conteúdo |
|---|---|
| [CitizenChain white paper](../../../CitizenChainWhitepaper.md) | Conceito do projeto, desenho da cadeia soberana, emissão de moeda, identidade, governança e produtos de apoio |
| [CitizenChain lista de implantação](../../../CitizenChainDeployment.md) | Adaptação, criação, nó, RPC, interoperabilidade e aceitação do National Fork |
| Descrição do nó [Descrição do nó](../../../CitizenChainNode.md) | Nós, carteiras, mineração, instituições e funções de desktop |
| [Descrição do tempo de execução](../../../CitizenChainRuntime.md) | Identidade na rede, ativos, instituições, votação e regras públicas |
| [OnState explicação](../../../CitizenChainOnState.md) | Bancada de organização, login, posição e processamento de negócios |

## Participe do desenvolvimento e licenciamento

Os problemas podem ser relatados via [Issues](https://github.com/crcfrcn/citizenchain/issues) e melhorias enviadas via Pull Request. Alterações envolvendo contas, permissões, votação, criação, moeda ou protocolos cross-chain devem ser sincronizadas com os documentos e aceitação correspondentes, e seu escopo de compatibilidade deve ser esclarecido.

O código independente **neste armazém adota MIT**. Componentes upstream, modificações derivadas e distribuições combinadas mantêm seus respectivos termos aplicáveis, consulte [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) e [GPL-3.0](../../../LICENSE-GPL-3.0). Graças ao Polkadot SDK e a vários projetos upstream de código aberto.

---

Esta tradução é uma tradução automática; os comandos, caminhos e nomes de interface permanecem os mesmos e o significado técnico está sujeito ao texto original em chinês simplificado. [简体中文](../../../README.md)
