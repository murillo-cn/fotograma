# Relatório de desempenho

**Medido sem GPU.** O ambiente tinha 4 núcleos virtuais e o Direct3D era emulado por software (Wine com llvmpipe). Os números servem como piso e para comparar versões; não representam uma placa NVIDIA.

| Cenário | Resultado |
|---|---|
| 640×360 a 30 fps | 30,1 fps; 15,5 ms da captura simulada até a webcam; 14,1 ms de processamento por quadro |
| 1080p60, sobrecarregado de propósito | 10,3 fps; latência estável em 104 ms, sem acumular; quadros atrasados descartados |
| Windows real, máquina virtual sem GPU, 640×360 | 19 a 30 fps em quatro execuções; 51 a 73 ms. Em 1080p60, 3 a 4 fps: sem GPU não é utilizável |
| Navegador, 1280×720 | cerca de 20 fps com câmera falsa; 30,9 ms |
| App Android no emulador, 1280×720 | cerca de 1 fps, 60 a 160 ms na maioria das medições. O emulador roda sem aceleração e codifica vídeo na CPU; o PC exibiu todos os quadros recebidos. Não serve para prever um celular real |
| Recuperação de queda e de travamento da rede | automática, sem novo pareamento |
| Instalador | cerca de 3 MB; app Android, 1,7 MB |

A latência inclui rede local, decodificação, cor e entrega à webcam. Não inclui a exposição do sensor, a fila interna da câmera nem o aplicativo de chamada.

## Precisa ser medido em hardware real

4K30 e 1080p60 são metas do projeto, **ainda não comprovadas**. O orçamento é 33,3 ms por quadro em 4K30 e 16,7 ms em 1080p60. O caminho foi desenhado para caber nele: decodificação e cor ficam na GPU, com uma única cópia para a memória, a da saída da webcam.

Para medir, conecte o celular e leia a barra inferior: fps efetivo, latência, tempo de processamento e quadros perdidos. Os mesmos dados saem em `stats` com `FOTOGRAMA_LOG`.

## Correções feitas por causa das medições

- Em PC lento, a webcam piscava a tela "sem sinal" quando lia durante a gravação de um quadro. Agora tenta de novo.
- Sem o decodificador HEVC do Windows, o motor travava. Agora pede H.264 ao celular.
- PC sobrecarregado acumulava 789 ms de atraso. Passou a pular a renderização, sem pular a decodificação: 104 ms.
- Fila de decodificação limitada a 8 quadros.
