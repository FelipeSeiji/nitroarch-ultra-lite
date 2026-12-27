# NitroArch Ultra Lite 0.1.2

## Janela principal

F6 abre o diálogo de edição de ZIP e extração em lote. Também é possível clicar no texto no cabeçalho. Instale nitroarch-plus ao lado do binário. O diálogo usa processos temporários, cujo consumo deve ser incluído ao medir a operação.

Estas alterações estão no código-fonte da branch principal. Para usá-las, recompile o projeto. Pacotes anteriores podem não incluir esses atalhos.


## Script auxiliar

Requer Python 3, KDialog, `7z` e o NitroArch em `~/.local/bin`. Execute sem argumentos para escolher a operação. Para editar uma cópia de trabalho e substituir o ZIP só após verificação, use `nitroarch-plus add pacote.zip arquivo` ou `nitroarch-plus delete pacote.zip entrada`. A extração em lote cria um diretório novo por pacote com `nitroarch-plus extract destino a.zip b.tar.gz`. Use ZIPs locais de confiança sem senha.

Depois de instalar o programa principal, execute na raiz do repositório:

```sh
install -Dm755 nitroarch-plus "$HOME/.local/bin/nitroarch-plus"
```


Gerenciador de pacotes compactados para Linux x86-64. Interface em Rust com X11/XWayland, FreeType e XRender, leitura e criação com libarchive. Implementação independente inspirada no Xarchiver. A janela não usa GTK ou Qt. O seletor KDialog é iniciado sob demanda e usa Qt.

## Instalação

Extraia o ZIP e execute `./instalar.sh` na pasta do programa, sem sudo. O instalador copia o executável para ~/.local/bin e adiciona um atalho ao menu. Não troca o aplicativo padrão. Para usar sem instalação, execute `./nitroarch`. O binário foi compilado no Debian 13 com glibc. Requer libarchive.so.13, libX11.so.6, libfreetype.so.6, libXrender.so.1, a extensão XRender e DejaVu Sans. No Debian 13 os pacotes são libarchive13t64, libx11-6, libfreetype6, libxrender1, fonts-dejavu-core e kdialog. O terminal dispensa o seletor e o servidor gráfico.

## Interface

| Tecla | Operação |
|---|---|
| O | Abrir um pacote e listar entradas |
| N | Selecionar arquivos e criar um novo pacote |
| P | Compactar uma pasta com seu conteúdo |
| X | Escolher uma pasta e extrair tudo em uma subpasta nova com sufixo .extraido |
| T | Ler todas as entradas e verificar erros relatados pela biblioteca |
| Setas, roda, Page Up/Down, Home, End | Rolar a lista |
| Esc | Cancelar a tarefa entre blocos ou sair em repouso |
| Q | Sair após encerrar a operação |

Para cancelar um seletor já aberto, feche-o. A lista mostra no máximo as primeiras 10.000 entradas e até 1 MiB de nomes. O contador e as operações abrangem o pacote inteiro. A seleção de vários arquivos via KDialog usa um caminho por linha. Para nomes com quebras de linha, use o terminal.

## Terminal

```sh
./nitroarch fotos.zip
./nitroarch -l fotos.zip
./nitroarch -t fotos.zip
./nitroarch -x fotos.zip fotos-extraidas
./nitroarch -c viagem.zip foto.jpg notas.txt
./nitroarch -c backup.tar.gz Documentos
```

Criação de ZIP, TAR, TAR.GZ e TGZ. Leitura conforme a libarchive instalada. ZIP, TAR, TAR.GZ e 7z foram testados. Outros formatos, incluindo RAR, dependem do suporte da biblioteca e do método de compressão. O teste de leitura não comprova autenticidade.

O destino de extração precisa ser novo. A criação recusa sobrescrever pacotes e gravar dentro da origem. A extração recusa caminhos absolutos, componentes .., links e tipos especiais. Não há limite de bytes descompactados. Verifique o espaço disponível. Cancelamentos e erros podem deixar uma pasta parcialmente extraída. Os arquivos extraídos são privados e não preservam permissões executáveis, proprietário ou datas originais. Esta versão não edita pacotes existentes, não oferece extração seletiva nem solicita senhas.

## Compilação

Com Rust estável, Cargo, pkg-config, libfreetype-dev e um vinculador com suporte a -z pack-relative-relocs (glibc 2.36 ou posterior), execute `./build.sh`.

O executável distribuído foi gerado por `./compact.sh` com Rust nightly 1.103.0 (9431e4e32), componente rust-src e GNU strip com suporte a --strip-section-headers. Esse perfil recompila a biblioteca padrão para tamanho reduzido, desativa a formatação de depuração e aborta imediatamente em caso de pânico interno. Os erros esperados de leitura e escrita continuam sendo tratados. O perfil estável em build.sh produz um binário maior.

## Fontes e consumo na versão 0.1.2

O FreeType abre diretamente DejaVuSans.ttf nas pastas usuais do Debian, Fedora ou Arch Linux. Se não a encontrar, tenta /usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf. Não consulta o catálogo do Fontconfig. O XRender guarda as máscaras de caracteres na conexão com o servidor X até a janela fechar. O NitroArch não segue substituições de fonte do sistema. Caracteres ausentes na fonte selecionada podem aparecer como quadrados. O seletor externo KDialog pode carregar Fontconfig em seu próprio processo.

Medianas de cinco execuções alternadas por versão em Linux x86-64. Janela de 780 × 508. Memória do processo em /proc/PID/smaps_rollup e tempo de CPU das threads em schedstat. A medição de abertura usa os primeiros 500 ms. Rolagem com 120 eventos de seta para baixo separados por aproximadamente 12 ms. Os valores excluem o servidor X e o seletor externo.

| Medida | 0.1.1 | 0.1.2 |
|---|---:|---:|
| RSS da janela vazia | 12,48 MiB | 5,36 MiB |
| PSS da janela vazia | 3,02 MiB | 1,32 MiB |
| RSS com TAR de 10.100 entradas | 13,56 MiB | 6,51 MiB |
| CPU ao abrir a janela vazia | 54,84 ms | 10,47 ms |
| CPU ao abrir o TAR | 48,75 ms | 11,58 ms |
| CPU durante a rolagem | 24,81 ms | 24,40 ms |
| Executável compacto | 90.544 bytes | 90.368 bytes |

A diferença na rolagem é pequena em relação à variação entre execuções. As medições dependem do sistema e dos arquivos. A faixa de 5 a 7 MiB não representa um limite para outros conteúdos nem para a compactação e a extração.

## Histórico de medições da versão 0.1.1

O NitroArch usa os blocos da libarchive diretamente na leitura e na extração. Arquivos esparsos são gravados com deslocamentos, sem preencher os intervalos em memória. Na criação, a pasta inteira compartilha um buffer de 64 KiB. A prévia gráfica reúne os nomes em uma única string indexada por posições. A saída de listagem do terminal é agrupada para reduzir chamadas de escrita. A janela espera por eventos de entrada ou conclusão das tarefas, sem temporizador de atualização.

O binário passou de 398.864 para 90.544 bytes, sem incluir bibliotecas do sistema. Medianas de sete execuções alternadas em Linux x86-64, comparando a versão 0.1.0 com a 0.1.1. CPU de usuário e sistema e pico de RSS do processo foram medidos com wait4. Os testes de extração usaram um arquivo de 32 MiB com sequência repetida dos bytes 0 a 255. As listagens usaram 10.100 entradas vazias em cada formato.

| Operação | CPU anterior → atual | Pico RSS anterior → atual |
|---|---:|---:|
| Extrair ZIP | 68,7 → 64,5 ms | 5.868 → 5.416 KiB |
| Extrair TAR.GZ | 44,3 → 38,3 ms | 6.012 → 5.300 KiB |
| Listar ZIP | 117,7 → 93,2 ms | 7.252 → 6.976 KiB |
| Listar TAR | 59,9 → 34,5 ms | 5.812 → 5.196 KiB |
| Testar ZIP | 31,6 → 32,6 ms | 5.888 → 5.532 KiB |

Uma segunda série de 21 verificações de ZIP mostrou 36,6 → 33,7 ms de CPU. A variação entre séries impede atribuir um ganho consistente a essa operação.

Em uma amostra com a janela vazia, o RSS caiu de 13.200 para 12.820 KiB e o PSS de 3.287 para 3.088 KiB. Com o ZIP de 10.100 entradas, o RSS caiu de 16.188 para 15.468 KiB e o PSS de 6.289 para 5.566 KiB. O PSS contabiliza proporcionalmente as páginas compartilhadas. Nenhum acréscimo de CPU foi observado durante um segundo de repouso em cada cenário. As medições não incluem KDialog ou servidor X. Não foi medida a autonomia da bateria.
