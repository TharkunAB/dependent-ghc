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

main :: IO ()
main = do
  print $(checkReify 'P)
  print $(checkReify 'Ex)
  print (matchWithTypeP buildWithTypeE)
