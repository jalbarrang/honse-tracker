use egui_directx11::{Renderer, RendererOutput};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView, ID3D11Texture2D, D3D11_RENDER_TARGET_VIEW_DESC,
    D3D11_RENDER_TARGET_VIEW_DESC_0, D3D11_RTV_DIMENSION_TEXTURE2D, D3D11_TEX2D_RTV, D3D11_TEXTURE2D_DESC,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_B8G8R8X8_UNORM,
    DXGI_FORMAT_B8G8R8X8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;

use super::d3d11_state::PipelineState;

pub struct Painter {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    renderer: Renderer,
}

impl Painter {
    pub unsafe fn new(swapchain: &IDXGISwapChain) -> windows::core::Result<Self> {
        let device: ID3D11Device = unsafe { swapchain.GetDevice() }?;
        let context = unsafe { device.GetImmediateContext() }?;
        let renderer = Renderer::new(&device)?;
        Ok(Self {
            device,
            context,
            renderer,
        })
    }

    pub unsafe fn backbuffer_size(swapchain: &IDXGISwapChain) -> windows::core::Result<(u32, u32)> {
        let backbuffer: ID3D11Texture2D = unsafe { swapchain.GetBuffer(0) }?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { backbuffer.GetDesc(&raw mut desc) };
        Ok((desc.Width, desc.Height))
    }

    pub unsafe fn paint(
        &mut self,
        swapchain: &IDXGISwapChain,
        ctx: &egui::Context,
        output: RendererOutput,
    ) -> windows::core::Result<()> {
        let backbuffer: ID3D11Texture2D = unsafe { swapchain.GetBuffer(0) }?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { backbuffer.GetDesc(&raw mut desc) };

        let view_desc = D3D11_RENDER_TARGET_VIEW_DESC {
            Format: gamma_view_format(desc.Format),
            ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_RTV { MipSlice: 0 },
            },
        };
        let mut rtv: Option<ID3D11RenderTargetView> = None;
        unsafe {
            self.device
                .CreateRenderTargetView(&backbuffer, Some(&raw const view_desc), Some(&raw mut rtv))
        }?;
        let Some(rtv) = rtv else {
            return Ok(());
        };

        {
            let _restore = unsafe { PipelineState::save(&self.context) };
            self.renderer.render(&self.context, &rtv, ctx, output)?;
        }

        drop(rtv);
        Ok(())
    }
}

pub unsafe fn output_window(swapchain: &IDXGISwapChain) -> Option<isize> {
    let desc = unsafe { swapchain.GetDesc() }.ok()?;
    (!desc.OutputWindow.0.is_null()).then_some(desc.OutputWindow.0 as isize)
}

#[must_use]
pub fn gamma_view_format(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_B8G8R8X8_UNORM_SRGB => DXGI_FORMAT_B8G8R8X8_UNORM,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_formats_are_downgraded_for_gamma_blending() {
        assert_eq!(
            gamma_view_format(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
        assert_eq!(
            gamma_view_format(DXGI_FORMAT_B8G8R8A8_UNORM_SRGB),
            DXGI_FORMAT_B8G8R8A8_UNORM
        );
    }

    #[test]
    fn non_srgb_formats_pass_through() {
        assert_eq!(
            gamma_view_format(DXGI_FORMAT_R8G8B8A8_UNORM),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
    }
}
