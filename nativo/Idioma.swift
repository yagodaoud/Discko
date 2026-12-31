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
        "Tocar / pausar": "Play / Pause", "Próxima": "Next", "Anterior": "Previous", "Fonte": "Source", "Automática (Spotifast primeiro)": "Automatic (Spotifast first)", "Tema": "Theme", "Exibição": "Display Mode", "Papel de parede (atrás dos ícones)": "Wallpaper (behind icons)", "Papel de parede": "Wallpaper", "Papel de parede só quando estiver tocando": "Wallpaper only while playing", "Só quando estiver tocando": "Only while playing", "O papel de parede some 20 s depois da pausa": "The wallpaper leaves 20 s after you pause", "Sair do papel de parede": "Exit Wallpaper",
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
    var out = Tongue.english ? Tongue.table[s] ?? s : s, from = out.startIndex
    for v in values { // depois do que já entrou: um título com "%@" não atrapalha
        guard let r = out.range(of: "%@", range: from..<out.endIndex) else { break }
        let at = out.distance(from: out.startIndex, to: r.lowerBound), t = "\(v)"
        out.replaceSubrange(r, with: t); from = out.index(out.startIndex, offsetBy: at + t.count)
    }
    return out
}
