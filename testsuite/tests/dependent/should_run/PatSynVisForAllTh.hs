{-# LANGUAGE ExplicitNamespaces #-}
{-# LANGUAGE PatternSynonyms #-}
{-# LANGUAGE RequiredTypeArguments #-}
{-# LANGUAGE TemplateHaskell #-}

module Main where

import Language.Haskell.TH
import PatSynVisForAllThLib

hasVisForAll :: Type -> Bool
hasVisForAll (ForallVisT _ _) = True
hasVisForAll (ForallT _ _ t)  = hasVisForAll t
hasVisForAll _                = False

checkReify :: Name -> Q Exp
checkReify n = do
  info <- reify n
  case info of
    PatSynI _ ty -> if hasVisForAll ty then [| True |] else [| False |]
    _            -> fail ("Expected PatSynI for " ++ show n)

buildWithTypeE :: T Int
buildWithTypeE =
  $(pure (AppE (AppE (ConE 'P) (TypeE (ConT ''Int))) (LitE (IntegerL 9))))

matchWithTypeP :: T Int -> Int
matchWithTypeP =
  $(do x <- newName "x"
       pure (LamE [ConP 'P [] [TypeP (ConT ''Int), VarP x]] (VarE x)))

-- T1-22 Bug A & Bug B: quote-splice round-trip of mixed universal and
-- visible-universal + visible-existential (empty required context) signatures.
$( [d|
    pattern QSpliced :: forall a. forall b -> (a, b) -> U a b
    pattern QSpliced b p = MkU b p

    pattern BothNoReqSpliced :: forall a -> () => forall b -> Show b => a -> b -> Pair a
    pattern BothNoReqSpliced a b x y = MkPair a b x y
  |] )

-- Also splice a pattern synonym signature directly from reify output.
$(do PatSynI _ qTy <- reify 'QLib
     PatSynI _ bTy <- reify 'BothNoReqLib
     let qName = mkName "QReified"
         bName = mkName "BothNoReqReified"
         a = mkName "a"
         b = mkName "b"
         p = mkName "p"
         x = mkName "x"
         y = mkName "y"
     pure
       [ PatSynSigD qName qTy
       , PatSynD qName (PrefixPatSyn [b, p]) ImplBidir (ConP 'MkU [] [VarP b, VarP p])
       , PatSynSigD bName bTy
       , PatSynD bName (PrefixPatSyn [a, b, x, y]) ImplBidir (ConP 'MkPair [] [VarP a, VarP b, VarP x, VarP y])
       ])

useQ :: U Int Bool -> Int
useQ (QSpliced Bool (n, _)) = n

useQReified :: U Int Bool -> Int
useQReified (QReified Bool (n, _)) = n

useBoth :: Pair Int -> String
useBoth (BothNoReqSpliced Int _ n y) = show n ++ ":" ++ show y

useBothReified :: Pair Int -> String
useBothReified (BothNoReqReified Int _ n y) = show n ++ ":" ++ show y

main :: IO ()
main = do
  print $(checkReify 'P)
  print $(checkReify 'Ex)
  print $(checkReify 'QSpliced)
  print $(checkReify 'BothNoReqSpliced)
  print (matchWithTypeP buildWithTypeE)
  print (useQ (QSpliced Bool (7, True)))
  print (useQReified (QReified Bool (8, False)))
  putStrLn (useBoth (BothNoReqSpliced Int Bool 3 True))
  putStrLn (useBothReified (BothNoReqReified Int Char 4 'z'))
