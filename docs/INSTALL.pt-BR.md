# Instalação e atualizações nativas

## Instalador do usuário

```sh
curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh
```

O instalador só é compatível com Linux x86-64 por enquanto. Ele usa HTTPS,
baixa a versão estável mais recente do GitHub, compara o arquivo com seu
SHA-256, rejeita caminhos e links inesperados dentro do tar.gz, verifica as
bibliotecas dinâmicas com `ldd` e executa `kelowa --version` antes de
substituir o arquivo. Não precisa de privilégios de root. Se já existir outra
versão, ela é mantida como `kelowa.previous`.

O SHA-256 detecta um download incompleto ou alterado durante o transporte. O
arquivo de soma acompanha a mesma versão no GitHub e não é uma assinatura
criptográfica independente do autor.

## Dependências de execução

O binário de release usa glibc e se liga a `libxcb.so.1`,
`libxkbcommon.so.0` e `libxkbcommon-x11.so.0`, além das bibliotecas básicas da
glibc e libgcc. O sistema precisa de um compositor gráfico e de uma sessão
Wayland ou X11. Os recursos Vulkan e as capacidades do compositor também podem
depender do driver gráfico e do loader Vulkan.

O workflow compila sobre Ubuntu 22.04 para evitar depender de bibliotecas mais
novas do que as presentes nessa base. O instalador verifica o enlace do
binário e detalha qualquer biblioteca ausente; você pode instalar o pacote que
fornece o SONAME ausente nos repositórios da sua distribuição.

## Atualizar e remover

- `kelowa --version` imprime a versão instalada.
- `kelowa --update` instala a versão estável mais recente depois de verificar o
  SHA-256, o formato ELF, a arquitetura, as dependências e a inicialização da
  nova versão.
- `kelowa --uninstall` remove o binário do usuário, sua cópia anterior, o
  lançador, o ícone e o metainfo. Mantém ajustes, catálogo, downloads e cache.

A atualização só substitui uma instalação executável e gravável que pertence
ao usuário dentro da sua pasta HOME. Para Flatpak ou uma instalação gerenciada
por DEB, RPM, AUR ou outro gerenciador, use esse gerenciador. A substituição é
feita com `rename` atômico no mesmo diretório; se a verificação do novo binário
falhar, a versão anterior é restaurada.

Tags `vX.Y.Z` publicam uma versão estável e tags com sufixo, como `-rc.1`, são
marcadas como pré-lançamento. O endpoint `releases/latest` seleciona a última
versão estável. O instalador nativo continua voltado a Linux x86-64 e verifica
as bibliotecas disponíveis antes de substituir uma versão existente. O Kelowa
é distribuído por esse comando on-line ou pelo arquivo tar.gz publicado com
sua soma SHA-256.
