{-# LANGUAGE MagicHash #-}

module Avx512Hidden (
    vpternlogd#,
    vpternlogq#,
    vpconflictd#,
    vpconflictq#,
    vpshufbitqmb#,
    vgf2p8mulb#,
    vgf2p8affineinvqb#,
    vpermt2b#,
    vpermt2w#,
    vpopcntq#,
    vpcompressb#,
    vpexpandb#,
    vpcompressw#,
    vpexpandw#,
    vpshldvq#,
    vpshrdvq#,
    vpshldvd#,
    vpshrdvd#,
    vaesenc#,
    vaesenclast#,
    vaesdec#,
    vaesdeclast#,
    vpminsdk#,
    vpmaxsdk#,
    vpminswk#,
    vpmaxswk#,
    vpopcntqz#,
    vplzcntdz#,
    vplzcntqz#,
) where

import GHC.Base
import GHC.Exts
