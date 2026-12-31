import Foundation

// MARK: - Idioma: o texto em português é a chave, e aqui fica o inglês

enum Tongue {
    /// "auto" segue o Mac; "pt" e "en" são escolha da pessoa.
    static var choice: String { UserDefaults.standard.string(forKey: "idioma") ?? "auto" }
    private(set) static var english = pick()
    static func reload() { english = pick() }
    /// Português só para quem usa o Mac em português; o resto do mundo lê em inglês.
    private static func pick() -> Bool { choice == "auto" ? !(Locale.preferredLanguages.first ?? "").hasPrefix("pt") : choice == "en" }
    static var locale: Locale { Locale(identifier: english ? "en_US" : "pt_BR") }
    /// 12 ou 24 horas é gosto do Mac, não do idioma.
    static var hour: String { DateFormatter.dateFormat(fromTemplate: "j", options: 0, locale: .autoupdatingCurrent)?.contains("a") == true ? "h:mm" : "HH:mm" }

    static let table: [String: String] = [
        // menus
        "Sobre o Discko": "About Discko", "Ajustes…": "Settings…", "Escolher app de música…": "Choose Music App…", "Sair da conta do Spotify": "Log Out of Spotify", "Ver a abertura de novo": "Show Welcome Screen Again",
        "Ocultar o Discko": "Hide Discko", "Ocultar outros": "Hide Others", "Mostrar tudo": "Show All", "Encerrar o Discko": "Quit Discko", "Editar": "Edit", "Recortar": "Cut", "Copiar": "Copy", "Colar": "Paste", "Selecionar tudo": "Select All",
        "Buscar…": "Find…", "Reprodução": "Playback", "Visual": "View", "Janela": "Window", "Mostrar o Discko": "Show Discko", "Minimizar": "Minimize", "Fechar": "Close", "Sair da tela cheia": "Exit Full Screen", "Tela cheia": "Full Screen",
        "Tocar / pausar": "Play / Pause", "Próxima": "Next", "Anterior": "Previous", "Fonte": "Source", "Automática (Spotifast primeiro)": "Automatic (Spotifast first)", "Tema": "Theme", "Exibição": "Display Mode", "Papel de parede (atrás dos ícones)": "Wallpaper (behind icons)", "Papel de parede": "Wallpaper", "Papel de parede só com música": "Wallpaper only with music", "Na pausa, volta o seu de sempre": "When paused, your own comes back", "Sair do papel de parede": "Exit Wallpaper",
        "Letra na parede": "Lyrics on the wall", "Mostrar o relógio agora": "Show Clock Now", "Monitor": "Display", "Chiado de vinil": "Vinyl crackle", "Próximo monitor": "Next Display", "Esconder": "Hide", "Mostrar": "Show", "Abrir ao iniciar o Mac": "Open at login", "Sair": "Quit",
        // versão nova
        "Atualização disponível": "Update available", "Baixando… %@": "Downloading… %@", "Reiniciando…": "Restarting…", "Baixar pelo site": "Download from website",
        // barra
        "Posição da música": "Song position", "Volume": "Volume", "Aleatório": "Shuffle", "Aleatório ligado": "Shuffle on", "Tocar ou pausar": "Play or pause", "Tocar": "Play", "Pausar": "Pause", "Repetir": "Repeat", "Repetindo esta música": "Repeating this song", "Repetindo a lista": "Repeating the list",
        "Curtir": "Like", "Tirar dos curtidos": "Remove from Liked Songs", "Letra": "Lyrics", "Esconder a letra": "Hide lyrics", "Temas": "Themes", "Onde tocar": "Where to play", "Tocando em %@": "Playing on %@", "Mover para outro monitor": "Move to another display",
        "Fixar o player": "Pin the player", "Soltar o player": "Unpin the player", "Ajustes": "Settings", "Buscar": "Search", "Fila e playlists": "Queue and playlists", "DJ: mudar a vibe": "DJ: change the vibe", "Mudo": "Mute", "Ligar o som": "Unmute", "Nenhum aparelho por perto": "No devices nearby",
        // papel de parede
        "Papel de parede: atrás dos ícones e do Dock": "Wallpaper: behind the icons and the Dock", "Atrás dos ícones e do Dock": "Behind the icons and the Dock", "Ativar": "Turn on", "Pra sair, clique no Discko no Dock ou na barra de menus": "To exit, click Discko in the Dock or the menu bar",
        // temas
        "Automático": "Automatic", "Do álbum": "Album", "Manhã": "Morning", "Noite": "Night", "Chuva": "Rain", "Entardecer": "Sunset", "Neon": "Neon", "Floresta": "Forest", "Hora dourada": "Golden hour", "Neve": "Snow", "Cidade": "City",
        "Manhã de dia, hora dourada às 16h, noite às 18h": "Morning by day, golden hour at 4 PM, night at 6 PM", "A sala pega as cores do disco que está tocando": "The room takes the colors of the record that's playing",
        // sala
        "Abrir a biblioteca e a busca": "Open library and search", "Sem letra pra essa música": "No lyrics for this song", "Abrindo o %@…": "Opening %@…", "Falta uma permissão": "Permission needed",
        "Ajustes → Privacidade e Segurança → Automação → Discko → %@": "System Settings → Privacy & Security → Automation → Discko → %@", "Escolha um disco": "Pick a record", "Clique aqui pra abrir o %@": "Click here to open %@", "Dê o play no %@ e ele toca aqui": "Press play in %@ and it plays here",
        "Abrir no %@": "Open in %@", "É este verso? Clique pra acertar a letra": "Is this the line? Click to sync the lyrics", "Falando agora": "Speaking now", "Ver tudo": "See all",
        // biblioteca
        "Biblioteca": "Library", "Limpar a busca": "Clear search", "Voltar": "Back", "Buscar ou colar um link": "Search or paste a link", "Fila": "Queue", "Tocando agora": "Now playing", "A seguir": "Up next",
        "Conecte sua conta do Spotify pra ver as músicas daqui.": "Connect your Spotify account to see the songs in here.", "Falta liberar a leitura das suas playlists. É só autorizar de novo no navegador.": "Discko still needs permission to read your playlists. Just authorize it again in the browser.", "Conectar": "Connect", "Liberar": "Allow",
        "O Spotify só mostra as músicas das playlists que são suas. Abra esta uma vez no Spotifast e ela aparece aqui.": "Spotify only shows the songs of playlists you own. Open this one once in Spotifast and it will show up here.", "O Spotify não respondeu.": "Spotify didn't respond.", "Tentar de novo": "Try again",
        "Nada por aqui ainda.": "Nothing here yet.", "Mostrando %@ de %@.": "Showing %@ of %@.", "Tocar este link": "Play this link", "Na sua biblioteca": "In your library", "No Spotify": "On Spotify", "No Música": "In Music", "No YouTube Music": "On YouTube Music", "Tocar “%@”": "Play “%@”", "Buscar “%@”": "Search “%@”", "Tocar do Spotify": "Play from Spotify",
        "Música “%@”": "Song “%@”", "Álbum “%@”": "Album “%@”", "Artista “%@”": "Artist “%@”", "Playlist “%@”": "Playlist “%@”", "Procurando…": "Searching…", "O Spotify não respondeu. Tente de novo daqui a pouco.": "Spotify didn't respond. Try again in a bit.",
        "Nada com esse nome. Confira se escreveu certo.": "Nothing by that name. Check the spelling.", "Conecte sua conta do Spotify pra ver o que vem depois e buscar qualquer música.": "Connect your Spotify account to see what's next and search for any song.",
        "A fila aparece aqui quando tiver música tocando.": "The queue shows up here when music is playing.", "Nada por aqui ainda. O que você ouvir vai aparecer.": "Nothing here yet. What you listen to will show up.",
        "Tudo": "All", "Músicas": "Songs", "Álbuns": "Albums", "Artistas": "Artists", "Playlists": "Playlists", "Busca": "Search", "1 música": "1 song", "%@ músicas": "%@ songs", "Colocar na fila": "Add to queue",
        "Curtidas": "Liked Songs", "Recentes": "Recent", "Pra você": "For you", "Mais ouvidas": "Most played", "Lançamentos": "New releases", "Podcasts": "Podcasts", "Pasta": "Folder", "Artista": "Artist", "Álbum · %@": "Album · %@",
        // ajustes
        "Música": "Music", "Conta do Spotify": "Spotify account", "Conectada: fila e busca": "Connected: queue and search", "Pra ver a fila e buscar": "To see the queue and search", "Sala": "Room", "Força da cor": "Color strength", "Nome na capa": "Name on the cover", "Música, artista e álbum": "Song, artist and album",
        "Por cima da barra do Mac": "Cover the menu bar", "Em tela cheia, a sala vai até o topo": "In full screen, the room reaches the top", "Player sempre visível": "Always show the player", "Letra e som": "Lyrics and sound", "Clique num verso pra pular até ele": "Click a line to jump to it", "Volume do chiado": "Crackle volume",
        "Descanso": "Screen saver", "Relógio com a música parada": "Clock when music is paused", "Nunca": "Never", "1 hora": "1 hour", "Escurecer a sala": "Dim the room", "Abertura": "Welcome screen", "Ver de novo": "Show again", "Idioma": "Language",
        // detalhes da sala
        "Detalhes da sala": "Room details", "Luz do abajur": "Lamp brightness", "Tom do abajur": "Lamp warmth", "Da foto": "As is", "Mais fraca": "Dimmer", "Mais forte": "Brighter", "Mais frio": "Cooler", "Mais quente": "Warmer", "Voltar ao padrão": "Back to default", "Em todos os temas": "In every theme", "Do tema": "By theme",
        "Toca-discos": "Turntable", "Vinho": "Burgundy", "Verde": "Green", "Azul": "Blue", "Preto": "Black", "Madeira": "Wood", "Carvalho": "Oak", "Freixo": "Ash", "Nogueira": "Walnut", "Ébano": "Ebony", "Clima": "Weather", "Nada": "None", "Poeira": "Dust",
        // abertura
        "Começar": "Get started", "Onde você ouve música?": "Where do you listen to music?", "Não instalado": "Not installed", "Aberto agora": "Open now", "Instalado": "Installed", "No navegador": "In browser", "Detectar sozinho": "Detect automatically", "Dá pra trocar depois nos Ajustes.": "You can change this later in Settings.",
        "PASSO %@ DE 3": "STEP %@ OF 3", "Falta só entrar": "Just log in", "Crie seu app no Spotify": "Create your Spotify app", "Cole este endereço": "Paste this address", "Cole o Client ID": "Paste the Client ID",
        "Você já criou um app pro Spotifast, e ele serve aqui também. Entrar libera a fila e a busca. A senha fica no site do Spotify.": "You already created an app for Spotifast, and it works here too. Logging in unlocks the queue and search. Your password stays on Spotify's website.",
        "Cada pessoa usa o próprio app, de graça. No painel, clique em Create app e use o nome e a descrição que quiser. A conta precisa ser Premium.": "Everyone uses their own app, for free. In the dashboard, click Create app and use any name and description you like. The account must be Premium.",
        "No formulário, cole em Redirect URIs. Depois marque Web API, aceite os termos e salve.": "In the form, paste it under Redirect URIs. Then check Web API, accept the terms and save.", "Ele aparece na página do app que você acabou de criar. Não é senha, só identifica o app.": "It's on the page of the app you just created. It's not a password, it only identifies the app.",
        "Entrar com o Spotify": "Log in with Spotify", "Abrir o painel": "Open the dashboard", "Já abri": "It's open", "Copiado": "Copied", "Já colei e salvei": "Pasted and saved", "Usar outro app": "Use another app", "Agora não": "Not now", "Bom som.": "Enjoy the music.",
        // conta
        "O Client ID tem 32 letras e números. Confira se copiou inteiro.": "The Client ID has 32 letters and numbers. Check that you copied all of it.", "Não consegui abrir a porta de resposta.": "Couldn't open the response port.", "Autorize no navegador que abriu…": "Authorize it in the browser window that opened…",
        "Passou do tempo. Tente de novo.": "Timed out. Try again.", "Tudo bem, nada foi conectado.": "All good, nothing was connected.", "Você não autorizou. É só tentar de novo quando quiser.": "You didn't authorize it. Try again whenever you like.", "Conectado. Pode voltar pro Discko.": "Connected. You can go back to Discko.",
        "Conectando…": "Connecting…", "O Spotify recusou a conexão. Confira o Client ID e tente de novo.": "Spotify refused the connection. Check the Client ID and try again.", "A autorização venceu. Conecte de novo.": "The authorization expired. Connect again.",
        "Não achei a autorização nas Chaves. Conecte de novo.": "Couldn't find the authorization in Keychain. Connect again.",
    ]
}

/// O texto no idioma da pessoa. Cada %@ recebe um valor, na ordem.
func tr(_ s: String, _ values: Any...) -> String {
    var out = Tongue.english ? Tongue.table[s] ?? Tongue.themes[s] ?? s : s, from = out.startIndex
    for v in values { // depois do que já entrou: um título com "%@" não atrapalha
        guard let r = out.range(of: "%@", range: from..<out.endIndex) else { break }
        let at = out.distance(from: out.startIndex, to: r.lowerBound), t = "\(v)"
        out.replaceSubrange(r, with: t); from = out.index(out.startIndex, offsetBy: at + t.count)
    }
    return out
}

// MARK: - Temas de fora: numa tabela à parte, para não esbarrar em quem mexe na outra

extension Tongue {
    static let themes: [String: String] = [
        // menus
        "Criar tema": "Create Theme", "Abrir tema": "Open Theme", "Editar tema": "Edit Theme", "Mover para o Lixo": "Move to Trash", "Mover o tema “%@” para o Lixo?": "Move the theme “%@” to the Trash?", "Cancelar": "Cancel",
        "Escolha um arquivo .disckotheme ou a pasta de um tema.": "Choose a .disckotheme file or a theme folder.", "Instalar o tema “%@”?": "Install the theme “%@”?", "Por %@": "By %@", "Sem autor": "No author", "Sem licença informada": "No license given",
        "Troca o tema “%@”, que você já tem.": "Replaces the theme “%@” you already have.", "Instalar e usar": "Install and Use", "Abrir no editor": "Open in Editor", "Esse tema não pôde ser aberto": "This theme could not be opened",
        // peças
        "Luz": "Light", "Disco": "Record", "Braço": "Tonearm", "Capa": "Cover", "Prateleira": "Shelf", "Na frente": "In front", "Peças do tema": "Theme parts",
        "Arraste até o centro da lâmpada ou da janela. O brilho da sala respira a partir daqui.": "Drag it to the center of the lamp or window. The room’s glow breathes from here.",
        "Encaixe o contorno na borda do vinil: puxe os lados, o alto e a base. Depois ponha o ponto do meio em cima do pino.": "Fit the outline to the edge of the record: pull the sides, the top and the bottom. Then put the middle dot on the pin.",
        "Arraste até a base do braço. O app desenha o braço, que acompanha a música.": "Drag it to the base of the tonearm. The app draws the arm, which follows the song.",
        "Leve os quatro cantos até o papel branco. Aqui entra a capa do disco que está tocando.": "Bring the four corners to the white card. The cover of the playing album goes here.",
        "Um quadro para cada disco: recentes, playlists ou a fila. O da direita é o mais recente ou o próximo.": "One frame per album: recents, playlists or the queue. The one on the right is the latest or the next.",
        "Escolha um pedaço liso de parede. A letra da música aparece aqui.": "Pick a plain piece of wall. The lyrics appear here.",
        "Contorne o que passa na frente do disco ou da capa, como uma planta. Clique para marcar os pontos e volte ao primeiro para fechar.": "Outline whatever sits in front of the record or the cover, like a plant. Click to add points and go back to the first one to close.",
        // editor
        "Editor de temas": "Theme Editor", "Nome da música": "Song title", "Álbum": "Album", "1. Foto": "1. Photo", "2. Peças": "2. Parts", "3. Pronto": "3. Finish", "Deitada": "Wide", "Em pé": "Tall",
        "Arraste uma foto para cá": "Drag a photo here", "Escolher foto": "Choose Photo", "Partir de uma cena do Discko": "Start from a Discko scene",
        "Traga a foto de qualquer lugar. Ela pode já ter um toca-discos e capas em branco, ou não ter nada disso: o que faltar o app pinta.": "Bring a photo of any place. It may already have a turntable and blank covers, or none of that: the app paints whatever is missing.",
        "Para janelas em pé, traga também uma foto em pé. Sem ela, o app recorta a deitada.": "For tall windows, bring a tall photo too. Without one, the app crops the wide photo.",
        "GERAR COM IA": "MAKE IT WITH AI", "Descreva o lugar. O pedido completo sai pronto para colar na ferramenta de imagem que você usa.": "Describe the place. You get a full prompt, ready to paste into the image tool you use.",
        "Sua ideia": "Your idea", "Pedido": "Prompt", "Copiar pedido": "Copy Prompt", "Salvar molde": "Save Guide", "Vou anexar o molde": "I will attach the guide",
        "O molde é um desenho com cada peça no lugar certo. Anexado ao pedido, a foto já sai quase encaixada.": "The guide is a drawing with every part in its place. Attach it to the prompt and the photo comes out almost aligned.",
        "Pedido copiado. Cole na ferramenta de imagem.": "Prompt copied. Paste it into your image tool.", "Copiar pedido para consertar": "Copy a Prompt to Fix This",
        "A foto já tem um vinil": "The photo already has a record", "A foto já tem a base do braço": "The photo already has the arm base", "Há um papel branco aqui": "There is a white card here", "Há papéis brancos aqui": "There are white cards here", "Capas flutuando": "Floating covers",
        "Discos: %@": "Albums: %@", "Desenhar contorno": "Draw Outline", "Apagar": "Clear", "Encaixar sozinho": "Fit Automatically",
        "CLIMA": "MOOD", "Dia": "Day", "Parado": "Still", "Folhas": "Leaves", "Gotas": "Raindrops", "Cor da luz": "Light color", "O dia, a noite e a chuva mudam a luz sobre as capas, o disco e o braço.": "Day, night and rain change the light on the covers, the record and the tonearm.",
        "Um tema é só uma foto e as posições das peças. Quem instala não recebe nenhum programa junto.": "A theme is just a photo and where its parts are. Whoever installs it gets no program with it.",
        "Nome do tema": "Theme name", "Seu nome ou apelido": "Your name or nickname", "Seu site (https://…)": "Your site (https://…)", "COMO A FOTO FOI FEITA": "HOW THE PICTURE WAS MADE", "Gerada por IA": "Made with AI", "Fotografia minha": "My own photograph", "Desenho": "Drawing", "Imagem 3D": "3D render", "Mistura": "Mixed",
        "LICENÇA": "LICENSE", "Livre, sem crédito (CC0)": "Free, no credit (CC0)", "Livre, com crédito (CC BY)": "Free, with credit (CC BY)", "Com crédito, sem uso comercial (CC BY-NC)": "With credit, non-commercial (CC BY-NC)", "Só para mim": "Just for me",
        "Use só imagens que você pode compartilhar. Personagens, marcas e fotos de outras pessoas não entram na galeria.": "Only use images you are allowed to share. Characters, brands and other people’s photos can’t go in the gallery.",
        "Salvar e usar": "Save and Use", "Exportar": "Export", "Salvar": "Save", "Não salvar": "Don’t Save", "Salvar o tema antes de fechar?": "Save the theme before closing?", "Tema salvo.": "Theme saved.", "Pronto. Mande esse arquivo para quem quiser usar o tema.": "Done. Send this file to anyone who wants the theme.",
        "Encontrei o disco e encaixei as peças. Confira cada uma.": "I found the record and fitted the parts. Check each one.", "Não vi um toca-discos nesta foto, então o app pinta o disco. Arraste cada peça para o lugar.": "I found no turntable in this photo, so the app paints the record. Drag each part into place.",
        "Foto trocada. As marcas ficaram onde estavam.": "Photo replaced. The marks stayed where they were.", "Encaixado. Confira de perto e ajuste se precisar.": "Fitted. Look closely and adjust if needed.", "Não achei a borda na foto. Chegue mais perto com as alças e tente de novo.": "I couldn’t find the edge in the photo. Move the handles closer and try again.",
        "A pasta do tema mudou. Já estou mostrando a versão nova.": "The theme folder changed. This is the new version.", "Escolha uma foto primeiro.": "Choose a photo first.", "Dê um nome ao tema.": "Give the theme a name.", "Essa foto é comprida demais. Use uma de até três vezes e meia.": "This photo is too long. Use one no more than three and a half times as long as it is wide.",
        "A letra da música aparece aqui": "The lyrics appear here", "um verso de cada vez": "one line at a time", "na parede da sua sala": "on the wall of your room",
        // o que pode estar errado num tema
        "Não encontrei esse tema.": "Theme not found.", "“%@” passa de %@ MB.": "“%@” is over %@ MB.", "O tema tem um atalho no lugar de um arquivo (“%@”).": "The theme has a link in place of a file (“%@”).", "“%@” não é um arquivo comum.": "“%@” is not a regular file.",
        "Falta o arquivo theme.json.": "The theme.json file is missing.", "O theme.json não é um JSON válido.": "theme.json is not valid JSON.", "Isto não é um tema do Discko (“format” deveria ser “%@”).": "This is not a Discko theme (“format” should be “%@”).", "Este tema foi feito para uma versão mais nova do Discko. Atualize o app.": "This theme was made for a newer version of Discko. Update the app.",
        "“%@” só pode ter letras minúsculas, números e hífens, de 3 a 64.": "“%@” can only have lowercase letters, numbers and hyphens, from 3 to 64.", "“%@” precisa ser um endereço https.": "“%@” must be an https address.", "“%@” precisa ter %@ itens.": "“%@” must have %@ items.", "“%@” aceita até %@ itens.": "“%@” takes up to %@ items.",
        "O tema não tem nenhuma foto: falta “wide” ou “tall”.": "The theme has no photo: “wide” or “tall” is missing.", "Falta a imagem “%@”.": "The image “%@” is missing.", "A imagem “%@” tem %@ por %@, e isso não combina com o “size” do tema.": "The image “%@” is %@ by %@, which does not match the theme’s “size”.",
        "Falta “%@” no theme.json.": "“%@” is missing from theme.json.", "“%@” precisa ser um texto.": "“%@” must be text.", "“%@” passa de %@ letras.": "“%@” is over %@ characters.", "“%@” só aceita: %@.": "“%@” only accepts: %@.", "“%@” está no formato errado.": "“%@” has the wrong format.",
        "“%@” precisa ser true ou false.": "“%@” must be true or false.", "“%@” precisa ser um número.": "“%@” must be a number.", "“%@” precisa ficar entre %@ e %@.": "“%@” must be between %@ and %@.", "“%@” precisa ser uma cor como #ffa145.": "“%@” must be a color like #ffa145.",
        "“%@” não serve como nome de imagem: use letras minúsculas, números, - e _, com .jpg, .png ou .webp, sem pastas nem endereços.": "“%@” can’t be an image name: use lowercase letters, numbers, - and _, ending in .jpg, .png or .webp, with no folders or web addresses.",
        "“%@” não tem o formato de uma foto %@.": "“%@” is not the shape of a %@ photo.", "em pé": "tall", "deitada": "wide", "“%@” fica fora da foto.": "“%@” is outside the photo.", "“%@” é pequeno demais ou fica fora da foto.": "“%@” is too small or outside the photo.", "“%@” precisa ter de 3 a 300 pontos.": "“%@” must have 3 to 300 points.",
        "Os cantos de “%@” precisam formar um quadro, nesta ordem: em cima à esquerda, em cima à direita, embaixo à direita, embaixo à esquerda.": "The corners of “%@” must form a frame, in this order: top left, top right, bottom right, bottom left.",
        "O disco (“%@”) está pequeno, grande ou torto demais para esta foto.": "The record (“%@”) is too small, too big or too skewed for this photo.", "O braço (“%@”) está perto ou longe demais do disco: ele não alcançaria a música.": "The tonearm (“%@”) is too close to the record or too far from it: it could not reach the groove.",
        "“%@” não é uma imagem JPG, PNG ou WebP.": "“%@” is not a JPG, PNG or WebP image.", "“%@” é uma animação. O tema precisa de uma imagem parada.": "“%@” is animated. The theme needs a still image.", "“%@” está corrompido.": "“%@” is damaged.",
        "“%@” é grande demais: %@ por %@ pixels. O limite é %@ milhões de pixels.": "“%@” is too big: %@ by %@ pixels. The limit is %@ million pixels.", "“%@” é pequena demais: %@ por %@ pixels. O lado menor precisa de pelo menos 480.": "“%@” is too small: %@ by %@ pixels. The shorter side needs at least 480.",
        "“%@” precisa ter fundo transparente: só o que fica na frente aparece pintado.": "“%@” needs a transparent background: only what sits in front should be painted.", "A foto": "The photo", "Não consegui abrir essa imagem.": "I couldn’t open this image.", "Essa imagem é grande demais.": "This image is too big.", "Não consegui gravar a imagem.": "I couldn’t save the image.",
        "O arquivo do tema está corrompido ou não é um tema do Discko.": "The theme file is damaged or is not a Discko theme.", "O arquivo do tema passa de %@ MB.": "The theme file is over %@ MB.", "O tema tem arquivos demais (%@). O limite é %@.": "The theme has too many files (%@). The limit is %@.", "O tema tenta gravar fora da pasta dele (“%@”).": "The theme tries to write outside its folder (“%@”).",
        "O arquivo do tema usa senha ou uma compressão que o Discko não lê.": "The theme file uses a password or a compression Discko can’t read.", "O tema aberto passa de %@ MB.": "The unpacked theme is over %@ MB.", "O tema tem dois arquivos com o mesmo nome (“%@”).": "The theme has two files with the same name (“%@”).",
    ]
}
