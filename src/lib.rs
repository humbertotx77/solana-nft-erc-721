use borsh::{BorshDeserialize, BorshSerialize};
use solana_program::{
    account_info::{next_account_info, AccountInfo},
    entrypoint,
    entrypoint::ProgramResult,
    msg,
    program::invoke,
    program_error::ProgramError,
    pubkey::Pubkey,
    system_instruction,
    sysvar::{rent::Rent, Sysvar},
};
use spl_token::instruction as token_instruction;

#[derive(BorshSerialize, BorshDeserialize, Debug)]
pub struct NFTMetadata {
    pub name: String,
    pub symbol: String,
    pub uri: String, // URI del JSON off-chain
    pub seller_fee_basis_points: u16,
    pub creators: Vec<Creator>,
}

#[derive(BorshSerialize, BorshDeserialize, Debug, Clone)]
pub struct Creator {
    pub address: Pubkey,
    pub verified: bool,
    pub share: u8,
}

#[derive(BorshSerialize, BorshDeserialize, Debug)]
pub enum NFTInstruction {
    /// Crear un nuevo NFT
    /// 0. [signer, writable] Creador
    /// 1. [writable] Cuenta del mint
    /// 2. [writable] Cuenta de metadata
    /// 3. [] Cuenta del programa de token
    /// 4. [] Cuenta del sistema
    /// 5. [] Sysvar Rent
    CreateNFT {
        name: String,
        symbol: String,
        uri: String,
    },
    
    /// Transferir NFT
    /// 0. [signer] Dueño actual
    /// 1. [writable] Cuenta de origen
    /// 2. [writable] Cuenta de destino
    /// 3. [] Cuenta del mint
    /// 4. [] Cuenta del programa de token
    TransferNFT,
    
    /// Verificar creador
    /// 0. [signer] Creador
    /// 1. [writable] Cuenta de metadata
    VerifyCreator,
}

entrypoint!(process_instruction);

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    instruction_data: &[u8],
) -> ProgramResult {
    let instruction = NFTInstruction::try_from_slice(instruction_data)?;

    match instruction {
        NFTInstruction::CreateNFT { name, symbol, uri } => {
            create_nft(program_id, accounts, name, symbol, uri)
        }
        NFTInstruction::TransferNFT => {
            transfer_nft(accounts)
        }
        NFTInstruction::VerifyCreator => {
            verify_creator(accounts)
        }
    }
}

fn create_nft(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    name: String,
    symbol: String,
    uri: String,
) -> ProgramResult {
    let accounts_iter = &mut accounts.iter();
    
    let creator = next_account_info(accounts_iter)?;
    let mint_account = next_account_info(accounts_iter)?;
    let metadata_account = next_account_info(accounts_iter)?;
    let token_program = next_account_info(accounts_iter)?;
    let system_program = next_account_info(accounts_iter)?;
    let rent_sysvar = next_account_info(accounts_iter)?;
    
    if !creator.is_signer {
        return Err(ProgramError::MissingRequiredSignature);
    }
    
    // 1. Crear cuenta del mint
    let rent = Rent::from_account_info(rent_sysvar)?;
    let mint_space = 82;
    let mint_lamports = rent.minimum_balance(mint_space);
    
    let create_mint_ix = system_instruction::create_account(
        creator.key,
        mint_account.key,
        mint_lamports,
        mint_space as u64,
        &spl_token::id(),
    );
    
    invoke(
        &create_mint_ix,
        &[creator.clone(), mint_account.clone(), system_program.clone()],
    )?;
    
    // 2. Inicializar mint (decimals = 0 para NFT)
    let init_mint_ix = token_instruction::initialize_mint(
        &spl_token::id(),
        mint_account.key,
        creator.key,
        None,
        0,
    )?;
    
    invoke(
        &init_mint_ix,
        &[mint_account.clone(), creator.clone(), token_program.clone()],
    )?;
    
    // 3. Crear cuenta asociada de token para el creador
    let creator_token_account = next_account_info(accounts_iter)?;
    
    let create_ata_ix = token_instruction::create_associated_token_account(
        creator.key,
        creator.key,
        mint_account.key,
        &spl_token::id(),
    );
    
    invoke(
        &create_ata_ix,
        &[creator.clone(), creator_token_account.clone(), mint_account.clone(), token_program.clone()],
    )?;
    
    // 4. Mina 1 token (NFT)
    let mint_to_ix = token_instruction::mint_to(
        &spl_token::id(),
        mint_account.key,
        creator_token_account.key,
        creator.key,
        &[],
        1,
    )?;
    
    invoke(
        &mint_to_ix,
        &[
            mint_account.clone(),
            creator_token_account.clone(),
            creator.clone(),
            token_program.clone(),
        ],
    )?;
    
    // 5. Congelar cuenta (opcional para NFT)
    let freeze_ix = token_instruction::freeze_account(
        &spl_token::id(),
        creator_token_account.key,
        mint_account.key,
        creator.key,
        &[],
    )?;
    
    invoke(
        &freeze_ix,
        &[
            creator_token_account.clone(),
            mint_account.clone(),
            creator.clone(),
            token_program.clone(),
        ],
    )?;
    
    // 6. Crear metadata
    let metadata = NFTMetadata {
        name,
        symbol,
        uri,
        seller_fee_basis_points: 500, // 5%
        creators: vec![Creator {
            address: *creator.key,
            verified: true,
            share: 100,
        }],
    };
    
    let metadata_data = metadata.try_to_vec()?;
    
    // Almacenar metadata en la cuenta
    let mut metadata_data_ref = metadata_account.data.borrow_mut();
    metadata_data_ref[..metadata_data.len()].copy_from_slice(&metadata_data);
    
    msg!("NFT creado exitosamente: {}", metadata.name);
    Ok(())
}