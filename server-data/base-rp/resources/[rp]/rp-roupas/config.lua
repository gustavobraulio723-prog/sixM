-- rp-roupas: configuração do DONO do servidor.
ConfigRoupas = {}
-- preço de cada peça (carteira). Por categoria (chave em inglês do catálogo); o resto usa precoPadrao.
ConfigRoupas.precoPadrao = 60
ConfigRoupas.preco = {
    ['Shoes'] = 90, ['Jackets & Coats'] = 120, ['Outfits & Uniforms'] = 250, ['Body Armor'] = 400,
    ['Watches'] = 150, ['Necklaces & Chains'] = 150, ['Rings'] = 100, ['Bags'] = 80,
}
-- false = de graça (bom para testar)
ConfigRoupas.cobrar = true
-- quantas roupas salvas cada personagem pode ter
ConfigRoupas.salvasMax = 5
-- itens por página na loja
ConfigRoupas.porPagina = 9
-- comando que abre a loja (sem lugar no mapa ainda: nenhuma loja do jogo foi medida)
ConfigRoupas.comando = 'roupas'
-- itens com estas marcas do catálogo não aparecem (1 travado por prêmio, 2 dado por prêmio, 4 sem loja, 8 da história)
ConfigRoupas.esconderMarcas = 0
