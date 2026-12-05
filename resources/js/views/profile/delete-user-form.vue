<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import Button from '../../components/ui/Button.vue'

const screen = useScreen()
</script>

<template>
    <section class="space-y-6">
        <header>
            <div class="text-lg font-medium text-gray-900">
                {{ __('Delete Account') }}
            </div>

            <p class="mt-1 text-sm text-gray-600">
                {{
                    __(
                        'Once your account is deleted, all of its resources and data will be permanently deleted. Before deleting your account, please download any data or information that you wish to retain.',
                    )
                }}
            </p>
        </header>

        <Button variant="danger" icon="" @click="screen.call('openConfirmation')">
            {{ __('Delete Account') }}
        </Button>
    </section>
</template>
